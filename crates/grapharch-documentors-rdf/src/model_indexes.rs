//! Ontologies, shape sets and taxonomies among the quick RDF reference pages:
//! each such file's page joins its Data section, under one index page.
use {
    super::model_kind::ModelKind,
    anyhow::Result,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::Stage,
        namespace::term,
        plain_text::PlainText,
        writer::GraphWriter,
    },
    grapharch_documentor_support::quads::quad,
    grapharch_known_vocabularies::{Provenance, VendoredListing},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::{collections::BTreeMap, fmt::Write},
};

const PROCESSOR: &str = "urn:grapharch:quick-rdf-model-indexes";
/// Most Markdown of one index: a page holds more, and its title and the
/// note on the files left out need little.
const LISTED_BYTES: usize = grapharch_core::limits::PAGE_CONTENT_BYTES * 3 / 4;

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
pub struct ModelIndexes {
    // bounded: the discovery source budget.
    entries: BTreeMap<ModelKind, Vec<Entry>>,
}

impl ModelIndexes {
    /// Place a model page in its section; returns the page's facts.
    pub fn add(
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
    pub fn add_vendored(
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
    pub async fn write(
        &self,
        writer: &GraphWriter,
        project: &NamedNode,
        markdown: &dyn GeneratedMarkdown,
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
                markdown
                    .page(project.as_str(), PROCESSOR, GeneratedPage {
                        source: id.as_str(),
                        id: &id,
                        path: &format!("{}index.md", kind.route()),
                        title: kind.title(),
                        route: kind.route(),
                        body,
                        revision: revision.clone(),
                    })?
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
