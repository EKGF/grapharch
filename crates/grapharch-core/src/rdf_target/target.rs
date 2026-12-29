//! One RDF renderer target: its collected sources, its declared formats and
//! the file each format publishes.
use {
    super::{
        format::{Format, Serialization},
        merged::MergedSources,
        names::{MediaType, RdfFileName},
        negotiation::Negotiation,
        source_text::SourceText,
    },
    crate::{Mistake, pdf_name::Slug, view::RevisionView},
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile,
    oxrdf::{NamedNode, Term},
    serde::{Deserialize, Serialize},
    std::{collections::BTreeSet, path::Path},
    tokio::io::BufWriter,
};

/// bounded: sources and formats one RDF target may declare.
const MAX_SOURCES: usize = 32;
const MAX_FORMATS: usize = 8;
/// The bytes buffered before a write reaches a published file.
const WRITE_BUFFER: usize = 64 << 10;

/// A file an RDF target published, with the media type it is served as.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishedRdfFile {
    pub name:       RdfFileName,
    pub media_type: MediaType,
}

pub struct RdfTarget {
    pub id:          NamedNode,
    pub slug:        Slug,
    sources:         Vec<NamedNode>,
    formats:         Vec<Format>,
    pub negotiation: Option<Negotiation>,
}

impl RdfTarget {
    /// Read and validate an RDF target definition.
    pub async fn read(
        view: &RevisionView,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<Self> {
        let slug = match Slug::declared(view, target).await? {
            Some(slug) => slug,
            _ => return view.refuse(Mistake::missing(target, "slug")).await,
        };
        let sources =
            Self::iris(view, target, "rdfSource", MAX_SOURCES).await?;
        if sources.is_empty() {
            return view.refuse(Mistake::missing(target, "rdfSource")).await;
        }
        let mut formats = Vec::new();
        for iri in Self::iris(view, target, "rdfFormat", MAX_FORMATS).await? {
            formats.push(Format::read(view, &iri).await?);
        }
        if formats.is_empty() {
            return view.refuse(Mistake::missing(target, "rdfFormat")).await;
        }
        if let Some(exact) =
            formats.iter().find(|f| matches!(f, Format::ExactSource(_))) &&
            sources.len() > 1
        {
            let mistake = Mistake::new(
                target,
                format!(
                    "publishes the text of its source as it is, because of \
                     `ga:rdfFormat {}`, and so needs exactly one ga:rdfSource",
                    exact.iri()
                ),
                "Keep one ga:rdfSource, or write another format, for example \
                 `ga:rdfFormat ga:TurtleFormat`",
            )
            .at("rdfSource");
            return view.refuse(mistake).await;
        }
        Ok(Self {
            id: target.clone(),
            slug,
            sources,
            formats,
            negotiation: Negotiation::read(view, project, target).await?,
        })
    }

    /// The names of the files the target publishes, one per declared format,
    /// in file-name order.
    pub async fn file_names(
        &self,
        view: &RevisionView,
    ) -> Result<Vec<RdfFileName>> {
        let mut names = Vec::new(); // bounded: MAX_FORMATS.
        for format in &self.formats {
            let extension = match format {
                Format::ExactSource(_) => {
                    let text = SourceText::id(&self.sources[0]);
                    let media_type =
                        MediaType::try_new(&view.text(&text, "format").await?)?;
                    Serialization::for_media_type(view, &media_type)
                        .await?
                        .extension
                },
                Format::Serialized(serialization) => {
                    serialization.extension.clone()
                },
            };
            names.push(RdfFileName::new(&self.slug, &extension));
        }
        names.sort();
        Ok(names)
    }

    async fn iris(
        view: &RevisionView,
        target: &NamedNode,
        property: &str,
        limit: usize,
    ) -> Result<Vec<NamedNode>> {
        let mut values = Vec::new();
        let mut rows = view.objects(target, property).await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                values.len() < limit,
                "RDF target {target} exceeds {limit} ga:{property} values"
            );
            let Term::NamedNode(value) = &row["value"] else {
                let value = &row["value"];
                return view
                    .refuse(Mistake::needs_identifier(target, property, value))
                    .await;
            };
            values.push(value.clone());
        }
        values.sort();
        Ok(values)
    }

    /// Write one file per declared format into `stage`, returning them in
    /// file-name order.
    pub async fn write(
        &self,
        view: &RevisionView,
        stage: &Path,
    ) -> Result<Vec<PublishedRdfFile>> {
        let mut sources = Vec::with_capacity(self.sources.len());
        for source in &self.sources {
            sources.push(SourceText::read(view, source).await?);
        }
        let mut serializations = Vec::new();
        let mut planned = Vec::new();
        for format in &self.formats {
            match format {
                Format::ExactSource(_) => {
                    let declared = Serialization::for_media_type(
                        view,
                        &sources[0].media_type,
                    )
                    .await?;
                    planned.push((format.iri().clone(), declared, true));
                },
                Format::Serialized(serialization) => {
                    serializations.push(serialization.clone());
                    planned.push((
                        format.iri().clone(),
                        serialization.clone(),
                        false,
                    ));
                },
            }
        }
        let mut names = BTreeSet::new();
        for (iri, serialization, _) in &planned {
            let name = RdfFileName::new(&self.slug, &serialization.extension);
            if !names.insert(name.clone()) {
                let mistake = Mistake::new(
                    &self.id,
                    format!("publishes {name} for more than one format"),
                    "Keep one of these formats",
                )
                .at_value("rdfFormat", &iri.clone().into());
                return view.refuse(mistake).await;
            }
        }
        let merged = if serializations.is_empty() {
            None
        } else {
            Some(MergedSources::parse(&sources).await?)
        };
        let mut files = Vec::with_capacity(planned.len());
        for (_, serialization, verbatim) in &planned {
            let name = RdfFileName::new(&self.slug, &serialization.extension);
            let path = stage.join(name.as_str());
            if *verbatim {
                async_fs_io::write_bytes(&path, sources[0].text.as_bytes())
                    .await?;
            } else {
                let sink = BufWriter::with_capacity(
                    WRITE_BUFFER,
                    AsyncFile::create(&path).await?,
                );
                merged
                    .as_ref()
                    .ok_or_else(|| {
                        anyhow::anyhow!("merged sources were not parsed")
                    })?
                    .serialize(serialization, sink)
                    .await?;
            }
            files.push(PublishedRdfFile {
                name,
                media_type: serialization.media_type.clone(),
            });
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(files)
    }
}
