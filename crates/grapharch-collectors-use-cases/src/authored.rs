//! Explicit authored use-case facts, one independently owned source per page.
mod catalogue;
mod metadata;
mod paths;
use {
    anyhow::Result,
    async_trait::async_trait,
    catalogue::{Catalogue, Page},
    grapharch_core::{
        Collector,
        SourceIdentity,
        UnreadableSource,
        dataset::identity,
        diagnostic_graph::Observer,
        namespace::RDF_TYPE,
        source_file::SourceRoot,
        view::RevisionView,
        writer::ContributionStream,
    },
    metadata::Relation,
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    std::{collections::BTreeMap, path::Path, sync::Arc},
};
const UC: &str = "https://ekgf.org/ontology/use-case#";

/// One valid page, with the relations that hold.
struct AuthoredUseCase {
    page:  Page,
    nodes: Arc<BTreeMap<String, NamedNode>>,
}

/// Expand one explicit subtree into small, concurrent per-file collectors.
/// The pages refer to each other, so they are read here as one catalogue. A
/// page that is no valid use case becomes a source that reports why.
pub async fn configured(
    project: &str,
    processor: &NamedNode,
    source: &str,
    root: &Path,
    view: &RevisionView,
) -> Result<Vec<Arc<dyn Collector>>> {
    let content = grapharch_core::source_discovery::discovery::content_root(
        root,
        view,
        &NamedNode::new(project)?,
    )
    .await?;
    let files = SourceRoot::enclosing(root).await?;
    let found = paths::discover(root, source).await?;
    let catalogue =
        Catalogue::read(project, processor, &content, &files, found).await?;
    let nodes: Arc<BTreeMap<_, _>> = Arc::new(
        catalogue
            .pages
            .iter()
            .map(|(id, page)| (id.clone(), page.node.clone()))
            .collect(), // bounded: the pages, at most 256.
    );
    // bounded: one collector per discovered entry.
    let mut work: Vec<Arc<dyn Collector>> = Vec::new();
    for left_out in catalogue.left_out {
        work.push(Arc::new(UnreadableSource::new(
            project,
            left_out.processor.as_str(),
            &left_out.source,
            &left_out.cause,
        )));
    }
    for page in catalogue.pages.into_values() {
        work.push(Arc::new(AuthoredUseCase {
            page,
            nodes: nodes.clone(),
        }));
    }
    Ok(work)
}

impl AuthoredUseCase {
    /// Changes with the file, and with what the other pages make of its
    /// relations.
    fn revision(&self) -> String {
        let mut parts = vec![self.page.revision.as_str()]; // bounded: the references and issues of one page.
        for relation in [Relation::PartOf, Relation::UsedIn] {
            parts.push(relation.property());
            parts.extend(
                self.page
                    .metadata
                    .targets(relation)
                    .iter()
                    .map(String::as_str),
            );
        }
        parts.extend(
            self.page.issues.iter().map(|issue| issue.message.as_str()),
        );
        identity("authored-use-case-v2", &parts).into_string()
    }
}

#[async_trait]
impl Collector for AuthoredUseCase {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.page.input.project.as_str(),
            processor: self.page.input.collector.as_str(),
            source:    self.page.input.source(),
            describes: self.page.input.describes(),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let Page { input, node, path, metadata, issues, .. } = &self.page;
        for quad in [
            Quad::new(
                node.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                NamedNode::new_unchecked(format!("{UC}UseCase")),
                GraphName::DefaultGraph,
            ),
            Quad::new(
                node.clone(),
                NamedNode::new_unchecked(
                    "http://www.w3.org/2000/01/rdf-schema#label",
                ),
                Literal::new_simple_literal(&metadata.title),
                GraphName::DefaultGraph,
            ),
            Quad::new(
                node.clone(),
                NamedNode::new_unchecked(grapharch_core::MARKDOWN_DESCRIPTION),
                Literal::new_simple_literal(&metadata.summary),
                GraphName::DefaultGraph,
            ),
            input.quad(
                node,
                "sourcePath",
                Literal::new_simple_literal(path),
            ),
        ] {
            stream.write(quad).await?;
        }
        for relation in [Relation::PartOf, Relation::UsedIn] {
            for target in metadata.targets(relation) {
                stream
                    .write(Quad::new(
                        node.clone(),
                        NamedNode::new_unchecked(format!(
                            "{UC}{}",
                            relation.property()
                        )),
                        self.nodes[target].clone(),
                        GraphName::DefaultGraph,
                    ))
                    .await?;
            }
        }
        for issue in issues {
            Observer {
                project:   input.project.as_str(),
                processor: input.collector.as_str(),
                source:    input.source(),
            }
            .contribute(stream, node, issue.clone())
            .await?;
        }
        Ok(self.revision())
    }
}
