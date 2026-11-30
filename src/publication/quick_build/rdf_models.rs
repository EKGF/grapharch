//! Ontologies, shape sets and taxonomies among the quick RDF reference pages:
//! each such file's page joins its Data subsection, under one index page.
use {
    super::quads::quad,
    crate::publication::{
        collect::{Collector, GeneratedPage, MarkdownFile},
        dataset::{Stage, identity},
        document::plain_text::PlainText,
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::{collections::BTreeMap, fmt::Write},
};

const PROCESSOR: &str = "urn:grapharch:quick-rdf-model-indexes";
/// Most model pages listed by one index.
const MAX_ENTRIES: usize = 256;

/// The kind of model an RDF file declares, in precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ModelKind {
    Ontology,
    Shapes,
    Taxonomy,
}

impl ModelKind {
    const ALL: [Self; 3] = [Self::Ontology, Self::Shapes, Self::Taxonomy];

    /// The classes whose instances make a file this kind of model.
    fn classes(self) -> &'static [&'static str] {
        match self {
            Self::Ontology => &["http://www.w3.org/2002/07/owl#Ontology"],
            Self::Shapes => {
                &[
                    "http://www.w3.org/ns/shacl#NodeShape",
                    "http://www.w3.org/ns/shacl#PropertyShape",
                ]
            },
            Self::Taxonomy => {
                &["http://www.w3.org/2004/02/skos/core#ConceptScheme"]
            },
        }
    }

    fn subsection(self) -> NamedNode {
        term(match self {
            Self::Ontology => "OntologiesSubsection",
            Self::Shapes => "ShapesSubsection",
            Self::Taxonomy => "TaxonomiesSubsection",
        })
    }

    fn title(self) -> &'static str {
        match self {
            Self::Ontology => "Ontologies",
            Self::Shapes => "Shapes",
            Self::Taxonomy => "Taxonomies",
        }
    }

    pub(super) fn route(self) -> &'static str {
        match self {
            Self::Ontology => "data/ontologies/",
            Self::Shapes => "data/shapes/",
            Self::Taxonomy => "data/taxonomies/",
        }
    }

    fn index(self, project: &NamedNode) -> NamedNode {
        identity("quick-rdf-model-index", &[
            project.as_str(),
            self.route(),
        ])
    }

    /// The first kind of model the file declares, if any, with the first
    /// resource declaring it, which names the page.
    pub(super) async fn of(
        source: &RevisionView,
    ) -> Result<Option<(Self, NamedNode)>> {
        for kind in Self::ALL {
            let classes: Vec<_> = kind
                .classes()
                .iter()
                .map(|class| format!("<{class}>"))
                .collect();
            let mut rows = source
                .dataset()
                .select(format!(
                    "SELECT ?s WHERE {{ VALUES ?class {{ {} }} {} \
                     FILTER(isIRI(?s)) }} ORDER BY ?s LIMIT 1",
                    classes.join(" "),
                    source.pattern("?s a ?class", 0)
                ))
                .await?;
            if let Some(row) = rows.next().await? &&
                let oxrdf::Term::NamedNode(root) = &row["s"]
            {
                return Ok(Some((kind, root.clone())));
            }
        }
        Ok(None)
    }
}

/// One listed model page.
struct Entry {
    title:  String,
    source: String,
    terms:  usize,
}

/// The model pages of one build, by kind.
#[derive(Default)]
pub(super) struct ModelIndexes {
    // bounded: MAX_ENTRIES per kind.
    entries: BTreeMap<ModelKind, Vec<Entry>>,
}

impl ModelIndexes {
    /// Place a model page in its subsection; returns the page's facts.
    pub(super) fn add(
        &mut self,
        project: &NamedNode,
        kind: ModelKind,
        page: &NamedNode,
        (title, source): (&str, &str),
        terms: usize,
    ) -> Result<[oxrdf::Quad; 2]> {
        let entries = self.entries.entry(kind).or_default();
        ensure!(
            entries.len() < MAX_ENTRIES,
            "more than {MAX_ENTRIES} {} files",
            kind.title()
        );
        entries.push(Entry {
            title: title.into(),
            source: source.into(),
            terms,
        });
        Ok([
            quad(page, "siteSubsection", kind.subsection()),
            quad(page, "parentTopic", kind.index(project)),
        ])
    }

    /// Write one index page per kind with pages, replacing earlier ones.
    pub(super) async fn write(
        &self,
        writer: &GraphWriter,
        project: &NamedNode,
    ) -> Result<()> {
        let mut bodies = Vec::new(); // bounded: three kinds.
        let mut hash = Sha256::new();
        for (kind, entries) in &self.entries {
            let mut body = String::from(
                "| Source file | Page | Documented terms |\n| --- | --- | \
                 ---: |\n",
            );
            for entry in entries {
                writeln!(
                    body,
                    "| `{}` | [{}]({}{}) | {} |",
                    entry.source.replace('`', "'"),
                    PlainText::new(&entry.title).cell(),
                    // Links name the page's source file, from this index's.
                    "../".repeat(kind.route().matches('/').count()),
                    entry.source,
                    entry.terms
                )?;
            }
            hash.update(kind.route().as_bytes());
            hash.update(body.as_bytes());
            bodies.push((*kind, body));
        }
        let revision = format!(
            "quick-rdf-model-indexes-v1:{}",
            hex::encode(hash.finalize())
        );
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                &revision,
                Stage::Document,
            )
            .await?;
        let result: Result<()> = async {
            for (kind, body) in bodies {
                let id = kind.index(project);
                MarkdownFile::generated(
                    project.as_str(),
                    PROCESSOR,
                    GeneratedPage {
                        source: id.as_str(),
                        id: &id,
                        path: &format!("{}index.md", kind.route()),
                        title: kind.title(),
                        route: kind.route(),
                        body,
                        revision: revision.clone(),
                    },
                )?
                .produce(&mut stream)
                .await?;
                for fact in [
                    quad(&id, "siteSubsection", kind.subsection()),
                    quad(&id, "type", term("SubsectionIndexPage")),
                ] {
                    stream.write(fact).await?;
                }
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}
