//! Stable code-reference pages materialized from collected observations.
mod api;
mod deliverables;
mod read;
mod render;
#[cfg(test)]
mod tests;
use {
    crate::publication::{
        RDF_TYPE,
        collect::{Collector, GeneratedPage, MarkdownFile},
        dataset::{Dataset, Stage, identity},
        term,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    oxrdf::{GraphName, NamedNode, Quad},
    std::collections::BTreeMap,
};
const PROCESSOR: &str = "urn:grapharch:code-reference";
pub(crate) const MAX_PAGES: usize = 8192;
const MAX_BYTES: usize = 32 * 1024 * 1024;

/// The Code sections this documentor contributes, declared in
/// `chapters.ttl`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum CodeSection {
    #[default]
    Modules,
    Deliverables,
    Api,
}

impl CodeSection {
    fn term(self) -> &'static str {
        match self {
            Self::Modules => "ModulesSection",
            Self::Deliverables => "DeliverablesSection",
            Self::Api => "ApiSubsection",
        }
    }
}

#[derive(Clone, Default)]
struct Node {
    observation: Option<NamedNode>,
    route:       String,
    name:        String,
    kind:        String,
    language:    String,
    parent:      Option<String>,
    source:      String,
    commit:      String,
    signature:   String,
    doc:         String,
    module:      bool,
    /// The page that heads its Code section.
    index:       bool,
    /// The Code section the page belongs to.
    section:     CodeSection,
    /// Pre-rendered Markdown placed after the documentation comment.
    listing:     String,
    issues:      Vec<crate::publication::diagnostics::Diagnostic>, /* bounded: Code metadata budget. */
}
impl Node {
    fn id(&self, project: &NamedNode) -> NamedNode {
        identity("code-reference-page", &[
            project.as_str(),
            &self.route,
        ])
    }
}
#[derive(Default)]
struct Index {
    // bounded: MAX_PAGES nodes and MAX_BYTES of retained presentation
    // metadata.
    nodes:        BTreeMap<String, Node>,
    bytes:        usize,
    multilingual: bool,
    children:     BTreeMap<String, Vec<String>>, // bounded by MAX_PAGES edges.
}
impl Index {
    fn multilingual(&self) -> bool { self.multilingual }

    fn label_roots(&mut self) -> Result<()> {
        let mut languages = self
            .nodes
            .values()
            .map(|node| node.language.as_str())
            .filter(|language| !language.is_empty());
        let first = languages.next();
        self.multilingual = languages.any(|language| Some(language) != first);
        if !self.multilingual {
            return Ok(())
        }
        for node in self
            .nodes
            .values_mut()
            .filter(|node| node.parent.as_deref() == Some("code/modules/"))
        {
            self.bytes += node.language.len() + " · ".len();
            ensure!(
                self.bytes <= MAX_BYTES,
                "code reference exceeds {MAX_BYTES} bytes"
            );
            node.name = format!("{} · {}", node.language, node.name);
        }
        Ok(())
    }

    fn overview(&self) -> String {
        let mut text = String::from(
            "Packages and modules discovered in the selected source.",
        );
        for language in ["Rust", "Python"] {
            if !self.nodes.values().any(|node| node.language == language) {
                continue
            }
            text.push(' ');
            if self.multilingual() {
                text.push_str(language);
                text.push(' ');
            }
            text.push_str(match language {
                "Rust" => {
                    if self.multilingual() {
                        "observations are lexical: conditional compilation, \
                         macro expansion and re-exports are not resolved."
                    } else {
                        "Observations are lexical: conditional compilation, \
                         macro expansion and re-exports are not resolved."
                    }
                },
                _ => {
                    if self.multilingual() {
                        "modules use collected qualified names from \
                         repository-root or src layouts."
                    } else {
                        "Modules use collected qualified names from \
                         repository-root or src layouts."
                    }
                },
            });
        }
        text
    }

    fn insert(&mut self, node: Node) -> Result<()> {
        self.bytes +=
            node.observation.as_ref().map_or(0, |id| id.as_str().len()) +
                node.commit.len() +
                node.route.len() +
                node.name.len() +
                node.kind.len() +
                node.language.len() +
                node.parent.as_ref().map_or(0, String::len) +
                node.source.len() +
                node.signature.len() +
                node.doc.len() +
                node.listing.len();
        ensure!(
            self.nodes.len() < MAX_PAGES && self.bytes <= MAX_BYTES,
            "code reference exceeds {MAX_PAGES} pages or {MAX_BYTES} bytes"
        );
        ensure!(
            !self.nodes.contains_key(&node.route),
            "ambiguous code reference URL: {}",
            node.route
        );
        if let Some(parent) = &node.parent {
            self.children
                .entry(parent.clone())
                .or_default()
                .push(node.route.clone());
        }
        self.nodes.insert(node.route.clone(), node);
        Ok(())
    }
}

pub(crate) async fn available(view: &RevisionView) -> Result<bool> {
    let pattern = view.pattern("?item a ?class", 0);
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?item WHERE {{ VALUES ?class {{ {} {} {} {} }} {pattern} \
             }} LIMIT 1",
            term("RustModule"),
            term("PythonCodeModule"),
            term("Deliverable"),
            term("Api")
        ))
        .await?;
    Ok(rows.next().await?.is_some())
}

pub(crate) async fn document(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
) -> Result<bool> {
    let snapshot = dataset
        .snapshot_document_input_for(project.as_str())
        .await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let mut index = Index::default();
    let links =
        crate::publication::source_link::SourceLinks::read(&view, project)
            .await?;
    read::rust(&view, &mut index).await?;
    read::python(&view, project, &mut index).await?;
    index.label_roots()?;
    if !index.nodes.is_empty() {
        index.insert(Node {
            observation: None,
            route:       "code/modules/".into(),
            name:        "Modules".into(),
            kind:        "overview".into(),
            language:    String::new(),
            parent:      None,
            source:      String::new(),
            commit:      String::new(),
            signature:   String::new(),
            doc:         index.overview(),
            module:      true,
            index:       true,
            section:     CodeSection::Modules,
            listing:     String::new(),
            issues:      Vec::new(),
        })?;
    }
    deliverables::read(&view, project, &mut index).await?;
    api::read(&view, &mut index).await?;
    let has_code = !index.nodes.is_empty();
    for node in index.nodes.values() {
        if let Some(parent) = &node.parent {
            ensure!(
                index.nodes.contains_key(parent),
                "code module parent is missing: {parent}"
            );
        }
    }
    for node in index.nodes.values() {
        let id = node.id(project);
        let path = format!("{}index.md", node.route);
        let body = index.body(node, links.as_ref())?;
        let revision = page_revision(node, &body);
        let page = MarkdownFile::generated(
            project.as_str(),
            PROCESSOR,
            GeneratedPage {
                source: id.as_str(),
                id: &id,
                path: &path,
                title: &node.name,
                route: &node.route,
                body,
                revision: revision.clone(),
            },
        )?;
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                id.as_str(),
                &revision,
                Stage::Document,
            )
            .await?;
        let result: Result<()> = async {
            page.produce(&mut stream).await?;
            for issue in &node.issues {
                crate::publication::diagnostic_graph::Observer {
                    project:   project.as_str(),
                    processor: PROCESSOR,
                    source:    issue
                        .location
                        .as_ref()
                        .map_or(node.route.as_str(), |location| {
                            location.file.as_str()
                        }),
                }
                .contribute(&mut stream, &id, issue.clone())
                .await?;
            }
            if let Some(subject) = &node.observation {
                stream
                    .write(Quad::new(
                        id.clone(),
                        term("subject"),
                        subject.clone(),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            stream
                .write(Quad::new(
                    id.clone(),
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("CodeReferencePage"),
                    GraphName::DefaultGraph,
                ))
                .await?;
            stream
                .write(Quad::new(
                    id.clone(),
                    term("section"),
                    term(node.section.term()),
                    GraphName::DefaultGraph,
                ))
                .await?;
            if node.index {
                stream
                    .write(Quad::new(
                        id.clone(),
                        NamedNode::new_unchecked(RDF_TYPE),
                        term("SectionIndexPage"),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            if node.module {
                stream
                    .write(Quad::new(
                        id.clone(),
                        NamedNode::new_unchecked(RDF_TYPE),
                        term("CodeModulePage"),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            if let Some(parent) = &node.parent {
                stream
                    .write(Quad::new(
                        id.clone(),
                        term("parentTopic"),
                        index.nodes[parent].id(project),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await?;
    }
    reconcile(dataset, writer, project, &index).await?;
    Ok(has_code)
}

fn page_revision(node: &Node, body: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for value in [
        node.route.as_str(),
        node.name.as_str(),
        node.parent.as_deref().unwrap_or(""),
        node.observation.as_ref().map_or("", |id| id.as_str()),
        body,
    ] {
        hash.update((value.len() as u64).to_le_bytes());
        hash.update(value.as_bytes());
    }
    format!("code-page-v1:{}", hex::encode(hash.finalize()))
}

async fn reconcile(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &NamedNode,
    index: &Index,
) -> Result<()> {
    let current: std::collections::BTreeSet<_> =
        index.nodes.values().map(|node| node.id(project)).collect(); // bounded: MAX_PAGES canonical page identities.
    let control = crate::publication::dataset::CONTROL;
    let processor = NamedNode::new(PROCESSOR)?;
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?source WHERE {{ GRAPH <{control}> {{ ?owner {} \
             ?version . ?version {} ?attempt . ?attempt {} {project} ; {} \
             {processor} ; {} ?source }} }}",
            term("head"),
            term("data"),
            term("project"),
            term("collector"),
            term("source")
        ))
        .await?;
    while let Some(row) = rows.next().await? {
        let oxrdf::Term::Literal(source) = &row["source"] else {
            anyhow::bail!("code document source must be an IRI string");
        };
        let id = NamedNode::new(source.value())?;
        if !current.contains(&id) {
            writer
                .remove(project.as_str(), PROCESSOR, source.value())
                .await?;
        }
    }
    Ok(())
}

fn segment(value: &str) -> Result<String> {
    ensure!(
        !value.is_empty() && value != "." && value != "..",
        "invalid empty code URL segment"
    );
    // Reversible UTF-8 hex escaping; '~' is itself escaped, so names cannot
    // collide.
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            out.push(char::from(byte));
        } else {
            use std::fmt::Write;
            write!(out, "~{byte:02x}")?;
        }
    }
    Ok(out)
}
