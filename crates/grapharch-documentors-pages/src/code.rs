//! Stable code-reference pages materialized from collected observations.
mod api;
mod deliverables;
mod fold;
mod read;
mod render;
mod rust;
#[cfg(test)]
mod tests;
mod variants;
use {
    anyhow::{Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::{Dataset, Stage, identity},
        diagnostics::{Diagnostic, Severity, SourceLocation},
        documentor::Documentor,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{GraphName, NamedNode, Quad},
    std::collections::BTreeMap,
};
const PROCESSOR: &str = "urn:grapharch:code-reference";
pub(crate) use grapharch_core::CODE_MAX_PAGES as MAX_PAGES;
/// Pages left to the deliverables and HTTP APIs of a large repository.
const OTHER_PAGES: usize = MAX_PAGES / 4;
/// Most modules, declarations, deliverables and operations documented.
const OBSERVATIONS: usize =
    grapharch_core::family_limits::PUBLICATION_ENTRIES as usize;
/// Most names, signatures and comments held while the pages are written.
const MAX_BYTES: usize = 256 * 1024 * 1024;
/// Most issues of the reference itself listed one by one.
const LISTED_ISSUES: usize = 256;
/// The route of the page above every package.
const MODULES: &str = "code/modules/";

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
            Self::Api => "ApiSection",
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
    issues:      Vec<Diagnostic>, // bounded: Code metadata budget.
    /// Items documented on this page for want of a page of their own.
    folded:      Vec<Node>, // bounded: OBSERVATIONS.
}
impl Node {
    fn id(&self, project: &NamedNode) -> NamedNode {
        identity("code-reference-page", &[
            project.as_str(),
            &self.route,
        ])
    }

    fn bytes(&self) -> usize {
        self.observation.as_ref().map_or(0, |id| id.as_str().len()) +
            self.commit.len() +
            self.route.len() +
            self.name.len() +
            self.kind.len() +
            self.language.len() +
            self.parent.as_ref().map_or(0, String::len) +
            self.source.len() +
            self.signature.len() +
            self.doc.len() +
            self.listing.len()
    }

    /// Where the item is declared, or its route when it has no source.
    fn location(&self) -> SourceLocation {
        match self.source.rsplit_once(':') {
            Some((file, line)) => {
                SourceLocation { file: file.into(), line: line.parse().ok() }
            },
            None if self.source.is_empty() => {
                SourceLocation::file(self.route.as_str())
            },
            None => SourceLocation::file(self.source.as_str()),
        }
    }
}
#[derive(Default)]
struct Index {
    // bounded: OBSERVATIONS nodes and MAX_BYTES of retained presentation
    // metadata; MAX_PAGES nodes once folded.
    nodes:        BTreeMap<String, Node>,
    bytes:        usize,
    multilingual: bool,
    children:     BTreeMap<String, Vec<String>>, /* bounded: OBSERVATIONS
                                                  * edges. */
    /// What concerns the reference rather than one page of it.
    issues:       Vec<Diagnostic>, // bounded: LISTED_ISSUES.
    unlisted:     usize,
    full:         bool,
    /// Whether every node has a page, which [`Self::fold`] settles.
    paged:        bool,
}
impl Index {
    fn multilingual(&self) -> bool { self.multilingual }

    fn label_roots(&mut self) {
        let mut languages = self
            .nodes
            .values()
            .map(|node| node.language.as_str())
            .filter(|language| !language.is_empty());
        let first = languages.next();
        self.multilingual = languages.any(|language| Some(language) != first);
        if !self.multilingual {
            return
        }
        for node in self
            .nodes
            .values_mut()
            .filter(|node| node.parent.as_deref() == Some(MODULES))
        {
            self.bytes += node.language.len() + " · ".len();
            node.name = format!("{} · {}", node.language, node.name);
        }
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

    /// Add `node`. One that cannot be added is reported, and `false` is
    /// returned.
    fn insert(&mut self, node: Node) -> Result<bool> {
        if self.full {
            return Ok(false)
        }
        if self.nodes.contains_key(&node.route) {
            self.report(
                Diagnostic::new(
                    Severity::Warning,
                    "code-reference-ambiguous",
                    format!(
                        "{} {} is declared more than once with the same name \
                         and kind; the first declaration is documented",
                        node.kind, node.name
                    ),
                    node.route.as_str(),
                )
                .at(node.location()),
            );
            return Ok(false)
        }
        let bytes = self.bytes + node.bytes();
        let items = if self.paged { MAX_PAGES } else { OBSERVATIONS };
        if self.nodes.len() >= items || bytes > MAX_BYTES {
            self.full = true;
            self.report(
                Diagnostic::new(
                    Severity::Error,
                    "code-reference-incomplete",
                    format!(
                        "The code reference is incomplete: it holds at most \
                         {items} items and {} MiB of names, signatures and \
                         comments. {} {} and what follows it are not \
                         documented.",
                        MAX_BYTES / (1024 * 1024),
                        node.kind,
                        node.name
                    ),
                    node.route.as_str(),
                )
                .at(node.location()),
            );
            return Ok(false)
        }
        self.bytes = bytes;
        if let Some(parent) = &node.parent {
            self.children
                .entry(parent.clone())
                .or_default()
                .push(node.route.clone());
        }
        self.nodes.insert(node.route.clone(), node);
        Ok(true)
    }

    /// Report `issue` of the reference on the first of its pages.
    fn report(&mut self, issue: Diagnostic) {
        if self.issues.len() < LISTED_ISSUES {
            self.issues.push(issue);
        } else {
            self.unlisted += 1;
        }
    }

    /// Give the issues of the reference to its first page.
    fn settle_issues(&mut self) {
        let mut issues = std::mem::take(&mut self.issues);
        if self.unlisted > 0 {
            issues.push(Diagnostic::new(
                Severity::Warning,
                "code-reference-ambiguous",
                format!(
                    "{} further issues of the code reference are not listed",
                    self.unlisted
                ),
                MODULES,
            ));
        }
        let first = if self.nodes.contains_key(MODULES) {
            self.nodes.get_mut(MODULES)
        } else {
            self.nodes.values_mut().next()
        };
        if let Some(page) = first {
            page.issues.append(&mut issues);
        }
    }
}

pub async fn available(view: &RevisionView) -> Result<bool> {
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

/// Writes the Code pages of a project: one per module, package and API.
pub struct CodePagesDocumentor<'a> {
    dataset: &'a Dataset,
    pages:   &'a dyn GeneratedMarkdown,
    project: &'a NamedNode,
}

impl<'a> CodePagesDocumentor<'a> {
    /// Document `project` from what `dataset` holds, writing pages with
    /// `pages`.
    pub fn new(
        dataset: &'a Dataset,
        pages: &'a dyn GeneratedMarkdown,
        project: &'a NamedNode,
    ) -> Self {
        Self { dataset, pages, project }
    }
}

#[async_trait]
impl Documentor for CodePagesDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project } = *self;
        let snapshot = dataset
            .snapshot_document_input_for(project.as_str())
            .await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let mut index = Index::default();
        let links = grapharch_core::source_link::SourceLinks::read_from_root(
            &view, project,
        )
        .await?;
        rust::read(&view, project, &mut index).await?;
        read::python(&view, project, &mut index).await?;
        index.label_roots();
        if !index.nodes.is_empty() {
            // One page is the overview; the deliverables and APIs follow.
            index.fold(MAX_PAGES - OTHER_PAGES - 1);
            let overview = index.overview();
            index.insert(Node {
                route: MODULES.into(),
                name: "Modules".into(),
                kind: "overview".into(),
                doc: overview,
                module: true,
                index: true,
                section: CodeSection::Modules,
                ..Node::default()
            })?;
        }
        index.full = false;
        index.paged = true;
        deliverables::read(&view, project, &mut index).await?;
        api::read(&view, &mut index).await?;
        index.settle_issues();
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
            let (body, cut) = index.body(node, links.as_ref())?;
            let revision = page_revision(node, &body);
            let page =
                pages.page(project.as_str(), PROCESSOR, GeneratedPage {
                    source: id.as_str(),
                    id: &id,
                    path: &path,
                    title: &node.name,
                    route: &node.route,
                    body,
                    revision: revision.clone(),
                })?;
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
                for item in node
                    .folded
                    .iter()
                    .filter_map(|item| item.observation.as_ref())
                {
                    stream
                        .write(Quad::new(
                            id.clone(),
                            term("documentsItem"),
                            item.clone(),
                            GraphName::DefaultGraph,
                        ))
                        .await?;
                }
                for issue in node.issues.iter().chain(&cut) {
                    grapharch_core::diagnostic_graph::Observer {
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
        Ok(())
    }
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
    let control = grapharch_core::dataset::CONTROL;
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
