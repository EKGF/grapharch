//! One data file as a DCAT distribution of the repository catalogue.
use {
    super::{
        DataFormat,
        kind::Signals,
        preview::{
            Preview,
            {self},
        },
    },
    anyhow::{Context, Result},
    async_fs_io::AsyncFile as File,
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        namespace::{RDF_TYPE, term},
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    std::path::Path,
    tokio::io::{AsyncReadExt, BufReader},
};

const PROCESSOR: &str = "urn:grapharch:data-distributions";
pub(crate) const DCAT: &str = "http://www.w3.org/ns/dcat#";
const DCT: &str = "http://purl.org/dc/terms/";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// Collects one data file's distribution record.
pub struct DataFile {
    project:  NamedNode,
    file:     SourceFile,
    relative: String,
    format:   DataFormat,
}

impl DataFile {
    /// The collector for `path`, or `None` when it is not a data file.
    pub fn new(
        project: &NamedNode,
        root: &Path,
        file: SourceFile,
    ) -> Result<Option<Self>> {
        let relative = grapharch_core::page::source_path(root, file.path())?;
        Ok(
            DataFormat::of(Path::new(&relative)).map(|format| {
                Self {
                    project: project.clone(),
                    file: file.clone(),
                    relative,
                    format,
                }
            }),
        )
    }

    /// The repository catalogue, also the one dataset all files belong to.
    pub(crate) fn catalog(project: &NamedNode) -> NamedNode {
        identity("data-catalog", &[project.as_str()])
    }

    pub(crate) fn distribution(
        project: &NamedNode,
        relative: &str,
    ) -> NamedNode {
        identity("data-distribution", &[project.as_str(), relative])
    }

    async fn digest(&self) -> Result<String> {
        let mut file = BufReader::new(File::open(self.file.path()).await?);
        let mut hash = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024]; // bounded: one read chunk.
        loop {
            let read = file.read(&mut buffer).await?;
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
        }
        Ok(hex::encode(hash.finalize()))
    }

    pub(super) async fn preview(&self, size: u64) -> Result<Preview> {
        let file = File::open(self.file.path()).await?;
        if let Some(format) = self.format.rdf() {
            let base = self.file.base()?;
            let (terms, truncated) =
                preview::rdf_terms(BufReader::new(file), format, base.as_str())
                    .await?;
            return Ok(Preview {
                terms: Some(terms),
                truncated,
                ..Preview::default()
            });
        }
        match self.format {
            DataFormat::Csv => preview::delimited_header(file, b',').await,
            DataFormat::Tsv => preview::delimited_header(file, b'\t').await,
            DataFormat::Parquet => preview::parquet_schema(file, size).await,
            DataFormat::Json | DataFormat::JsonLines | DataFormat::JsonLd => {
                preview::json_keys(file).await
            },
            _ => Ok(Preview::default()),
        }
    }
}

#[async_trait]
impl Collector for DataFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.file.name(),
            describes: Described::File(self.file.clone()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let size = async_fs_io::metadata(self.file.path()).await?.len();
        let digest = self.digest().await?;
        let preview = self
            .preview(size)
            .await
            .with_context(|| format!("preview {}", self.relative))?;
        let kind = Signals {
            relative: &self.relative,
            format:   self.format,
            preview:  &preview,
        }
        .kind();
        let catalog = Self::catalog(&self.project);
        let distribution = Self::distribution(&self.project, &self.relative);
        let contribution = identity("contribution", &[
            self.project.as_str(),
            PROCESSOR,
            self.file.name(),
        ]);
        let name = self.relative.rsplit('/').next().unwrap_or(&self.relative);
        let mut facts: Vec<(NamedNode, NamedNode, Term)> = vec![
            // bounded: fixed facts plus the preview budget.
            (
                catalog.clone(),
                rdf_type(),
                dcat("Catalog").into(),
            ),
            (
                catalog.clone(),
                rdf_type(),
                dcat("Dataset").into(),
            ),
            (
                catalog,
                dcat("distribution"),
                distribution.clone().into(),
            ),
            (
                distribution.clone(),
                rdf_type(),
                dcat("Distribution").into(),
            ),
            (
                distribution.clone(),
                dct("title"),
                Literal::new_simple_literal(name).into(),
            ),
            (
                distribution.clone(),
                term("distributionPath"),
                Literal::new_simple_literal(&self.relative).into(),
            ),
            (
                distribution.clone(),
                dcat("mediaType"),
                NamedNode::new(self.format.media_type_iri())?.into(),
            ),
            (
                distribution.clone(),
                dct("format"),
                Literal::new_simple_literal(self.format.label()).into(),
            ),
            (
                distribution.clone(),
                dcat("byteSize"),
                count(size),
            ),
            (
                distribution.clone(),
                term("distributionKind"),
                kind.iri().into(),
            ),
            (
                distribution.clone(),
                term("contribution"),
                contribution.clone().into(),
            ),
            (
                contribution,
                term("source"),
                Literal::new_simple_literal(self.file.name()).into(),
            ),
        ];
        if let Some(rows) = preview.rows {
            facts.push((
                distribution.clone(),
                term("rowCount"),
                count(rows),
            ));
        }
        if preview.truncated {
            facts.push((
                distribution.clone(),
                term("previewTruncated"),
                Literal::from(true).into(),
            ));
        }
        for (order, field) in preview.fields.iter().enumerate() {
            let node = identity("schema-field", &[
                distribution.as_str(),
                &order.to_string(),
            ]);
            facts.push((
                distribution.clone(),
                term("schemaField"),
                node.clone().into(),
            ));
            facts.push((
                node.clone(),
                rdf_type(),
                term("SchemaField").into(),
            ));
            facts.push((
                node.clone(),
                term("fieldName"),
                Literal::new_simple_literal(&field.name).into(),
            ));
            facts.push((
                node.clone(),
                term("fieldOrder"),
                count(order as u64),
            ));
            if let Some(kind) = &field.kind {
                facts.push((
                    node,
                    term("fieldType"),
                    Literal::new_simple_literal(kind).into(),
                ));
            }
        }
        if let Some(terms) = &preview.terms {
            facts.push((
                distribution.clone(),
                term("statementCount"),
                count(terms.statements),
            ));
            for (property, usages) in [
                ("classUsage", &terms.classes),
                ("predicateUsage", &terms.predicates),
            ] {
                for (used, uses) in usages {
                    let node = identity("term-usage", &[
                        distribution.as_str(),
                        property,
                        used.as_str(),
                    ]);
                    facts.push((
                        distribution.clone(),
                        term(property),
                        node.clone().into(),
                    ));
                    facts.push((
                        node.clone(),
                        rdf_type(),
                        term("TermUsage").into(),
                    ));
                    facts.push((
                        node.clone(),
                        term("usedTerm"),
                        used.clone().into(),
                    ));
                    facts.push((node, term("usageCount"), count(*uses)));
                }
            }
        }
        for (subject, predicate, object) in facts {
            stream
                .write(Quad::new(
                    subject,
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        Ok(format!(
            "data-distribution-v2:{}:{digest}",
            self.relative
        ))
    }
}

fn rdf_type() -> NamedNode { NamedNode::new_unchecked(RDF_TYPE) }

fn dcat(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{DCAT}{local}"))
}

fn dct(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{DCT}{local}"))
}

fn count(value: u64) -> Term {
    Literal::new_typed_literal(
        value.to_string(),
        NamedNode::new_unchecked(format!("{XSD}nonNegativeInteger")),
    )
    .into()
}
