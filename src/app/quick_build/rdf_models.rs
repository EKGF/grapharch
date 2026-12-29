//! Ontologies, shape sets and taxonomies among the quick RDF reference pages:
//! each such file's page joins its Data section, under one index page.
use {
    super::quads::quad,
    anyhow::Result,
    grapharch_collectors_markdown::MarkdownFile,
    grapharch_core::{
        Collector,
        GeneratedPage,
        dataset::{Stage, identity},
        namespace::term,
        plain_text::PlainText,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_known_vocabularies::{Provenance, VendoredListing},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::{collections::BTreeMap, fmt::Write},
};

const PROCESSOR: &str = "urn:grapharch:quick-rdf-model-indexes";
/// Most Markdown of one index: a page holds more, and its title and the
/// note on the files left out need little.
const LISTED_BYTES: usize = grapharch_core::limits::PAGE_CONTENT_BYTES * 3 / 4;

/// The kind of model an RDF file declares, in precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ModelKind {
    Ontology,
    /// An ontology that is a copy of an external vocabulary; never
    /// detected from content, only decided by its provenance.
    VendoredOntology,
    Shapes,
    Taxonomy,
}

impl ModelKind {
    /// The classes whose instances make a file this kind of model.
    fn classes(self) -> &'static [&'static str] {
        match self {
            Self::Ontology | Self::VendoredOntology => {
                &["http://www.w3.org/2002/07/owl#Ontology"]
            },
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

    pub(super) fn section(self) -> NamedNode {
        term(match self {
            Self::Ontology => "OntologiesSection",
            Self::VendoredOntology => "VendoredOntologiesSection",
            Self::Shapes => "ShapesSection",
            Self::Taxonomy => "TaxonomiesSection",
        })
    }

    fn title(self) -> &'static str {
        match self {
            Self::Ontology => "Ontologies",
            Self::VendoredOntology => "Vendored ontologies",
            Self::Shapes => "Shapes",
            Self::Taxonomy => "Taxonomies",
        }
    }

    pub(super) fn route(self) -> &'static str {
        match self {
            Self::Ontology => "data/ontologies/",
            Self::VendoredOntology => "data/vendored-ontologies/",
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

    /// The kind of model the file primarily declares, if any, with the
    /// resource that names the page. A file whose SHACL shapes outnumber its
    /// OWL classes and properties is a shape set, even if it also declares
    /// an ontology; otherwise an ontology comes first, then shapes, then a
    /// taxonomy. A file that declares classes or properties without an
    /// `owl:Ontology` is a vocabulary: an ontology without a naming resource.
    pub(super) async fn of(
        source: &RevisionView,
    ) -> Result<Option<(Self, Option<NamedNode>)>> {
        let ontology = first(source, Self::Ontology.classes()).await?;
        let shapes = count(source, Self::Shapes.classes()).await?;
        let terms = count(source, &OWL_TERMS).await?;
        if shapes > 0 && (ontology.is_none() || shapes > terms) {
            let root = match ontology {
                Some(ontology) => ontology,
                None => {
                    first(source, Self::Shapes.classes())
                        .await?
                        .expect("counted shapes exist")
                },
            };
            return Ok(Some((Self::Shapes, Some(root))));
        }
        if let Some(ontology) = ontology {
            return Ok(Some((Self::Ontology, Some(ontology))));
        }
        if let Some(scheme) = first(source, Self::Taxonomy.classes()).await? {
            return Ok(Some((Self::Taxonomy, Some(scheme))));
        }
        Ok((count(source, &VOCABULARY_TERMS).await? > 0)
            .then_some((Self::Ontology, None)))
    }
}

/// The classes of terms a vocabulary declares, with or without an ontology
/// header.
const VOCABULARY_TERMS: [&str; 7] = [
    "http://www.w3.org/2002/07/owl#Class",
    "http://www.w3.org/2000/01/rdf-schema#Class",
    "http://www.w3.org/2002/07/owl#ObjectProperty",
    "http://www.w3.org/2002/07/owl#DatatypeProperty",
    "http://www.w3.org/2002/07/owl#AnnotationProperty",
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#Property",
    "http://www.w3.org/2000/01/rdf-schema#Datatype",
];

/// The classes of OWL terms an ontology defines.
const OWL_TERMS: [&str; 4] = [
    "http://www.w3.org/2002/07/owl#Class",
    "http://www.w3.org/2002/07/owl#ObjectProperty",
    "http://www.w3.org/2002/07/owl#DatatypeProperty",
    "http://www.w3.org/2002/07/owl#AnnotationProperty",
];

fn values(classes: &[&str]) -> String {
    classes
        .iter()
        .map(|class| format!("<{class}>"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first named instance of any of `classes`.
async fn first(
    source: &RevisionView,
    classes: &[&str],
) -> Result<Option<NamedNode>> {
    let mut rows = source
        .dataset()
        .select(format!(
            "SELECT ?s WHERE {{ VALUES ?class {{ {} }} {} FILTER(isIRI(?s)) \
             }} ORDER BY ?s LIMIT 1",
            values(classes),
            source.contribution_pattern("?s a ?class", 0)
        ))
        .await?;
    Ok(match rows.next().await? {
        Some(row) => {
            match &row["s"] {
                oxrdf::Term::NamedNode(node) => Some(node.clone()),
                _ => None,
            }
        },
        None => None,
    })
}

/// How many distinct subjects are instances of any of `classes`.
async fn count(source: &RevisionView, classes: &[&str]) -> Result<u64> {
    let mut rows = source
        .dataset()
        .select(format!(
            "SELECT (COUNT(DISTINCT ?s) AS ?n) WHERE {{ VALUES ?class {{ {} \
             }} {} }}",
            values(classes),
            source.contribution_pattern("?s a ?class", 0)
        ))
        .await?;
    match rows.next().await?.as_ref().map(|row| &row["n"]) {
        Some(oxrdf::Term::Literal(n)) => Ok(n.value().parse()?),
        _ => Ok(0),
    }
}

/// One listed model page.
struct Entry {
    title:       String,
    source:      String,
    terms:       usize,
    /// A vendored ontology's publisher, version, licence and specification.
    external:    Option<VendoredListing>,
    /// Whether the site republishes the vendored ontology.
    republished: bool,
}

/// The model pages of one build, by kind.
#[derive(Default)]
pub(super) struct ModelIndexes {
    // bounded: the discovery source budget.
    entries: BTreeMap<ModelKind, Vec<Entry>>,
}

impl ModelIndexes {
    /// Place a model page in its section; returns the page's facts.
    pub(super) fn add(
        &mut self,
        project: &NamedNode,
        kind: ModelKind,
        page: &NamedNode,
        (title, source): (&str, &str),
        terms: usize,
    ) -> Result<[oxrdf::Quad; 2]> {
        let entries = self.entries.entry(kind).or_default();
        entries.push(Entry {
            title: title.into(),
            source: source.into(),
            terms,
            external: None,
            republished: false,
        });
        Ok([
            quad(page, "section", kind.section()),
            quad(page, "parentTopic", kind.index(project)),
        ])
    }

    /// List a vendored ontology's page under Vendored ontologies.
    pub(super) fn add_vendored(
        &mut self,
        project: &NamedNode,
        page: &NamedNode,
        (title, source): (&str, &str),
        provenance: &Provenance,
        republished: bool,
    ) -> Result<[oxrdf::Quad; 2]> {
        let facts = self.add(
            project,
            ModelKind::VendoredOntology,
            page,
            (title, source),
            0,
        )?;
        if let Some(entry) = self
            .entries
            .get_mut(&ModelKind::VendoredOntology)
            .and_then(|entries| entries.last_mut())
        {
            entry.external = provenance.listing();
            entry.republished = republished;
        }
        Ok(facts)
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
            if *kind == ModelKind::VendoredOntology {
                let body = vendored_index(entries)?;
                hash.update(kind.route().as_bytes());
                hash.update(body.as_bytes());
                bodies.push((*kind, body));
                continue;
            }
            let mut body = String::from(
                "| Source file | Page | Documented terms |\n| --- | --- | \
                 ---: |\n",
            );
            for (listed, entry) in entries.iter().enumerate() {
                if body.len() > LISTED_BYTES {
                    unlisted(&mut body, entries.len() - listed)?;
                    break;
                }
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
                    quad(&id, "section", kind.section()),
                    quad(&id, "type", term("SectionIndexPage")),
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

/// Say how many files an index has no room for.
fn unlisted(body: &mut String, files: usize) -> Result<()> {
    Ok(writeln!(
        body,
        "\n{files} more files are not in this table. Each has a page in the \
         navigation."
    )?)
}

/// The Vendored ontologies index: each copy with its publisher, version and
/// licence, linking its official specification.
fn vendored_index(entries: &[Entry]) -> Result<String> {
    let mut body = String::from(
        if entries.iter().any(|entry| entry.republished) {
            "These ontologies are copies of external vocabularies. This site \
             republishes each with its own specification and PDF; each links \
             its official specification, the authoritative source."
        } else {
            "These ontologies are copies of external vocabularies. Each links \
             its official specification; GraphArch publishes none of its own."
        },
    );
    body.push_str(
        "\n\n| Ontology | Publisher | Version | Licence | Specification | \
         Source file |\n| --- | --- | --- | --- | --- | --- |\n",
    );
    let route = ModelKind::VendoredOntology.route();
    for (listed, entry) in entries.iter().enumerate() {
        if body.len() > LISTED_BYTES {
            unlisted(&mut body, entries.len() - listed)?;
            break;
        }
        let external = entry.external.clone().unwrap_or(VendoredListing {
            publisher:     None,
            version:       None,
            license:       None,
            specification: None,
        });
        let cell = |value: Option<String>| {
            value.map_or_else(
                || "—".to_owned(),
                |value| PlainText::new(&value).cell(),
            )
        };
        writeln!(
            body,
            "| [{}]({}{}) External | {} | {} | {} | {} | `{}` |",
            PlainText::new(&entry.title).cell(),
            "../".repeat(route.matches('/').count()),
            entry.source,
            cell(external.publisher),
            cell(external.version),
            external.license.map_or_else(
                || "—".to_owned(),
                |license| format!("<{}>", license.as_str())
            ),
            external.specification.map_or_else(
                || "—".to_owned(),
                |spec| format!("[Official specification](<{}>)", spec.as_str())
            ),
            entry.source.replace('`', "'"),
        )?;
    }
    Ok(body)
}
