//! Document declared EKGF concepts and evidence from a retained contribution
//! set.
mod markdown;
mod model;
mod query;

use {
    crate::publication::core::{
        GeneratedMarkdown,
        GeneratedPage,
        dataset::{Dataset, Stage, identity},
        namespace::term,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    anyhow::Result,
    oxrdf::{GraphName, NamedNode, Quad},
};

const PROCESSOR: &str = "urn:grapharch:data-elements-documentor";
const TITLE: &str = "Data Elements";

pub(crate) async fn document(
    dataset: &Dataset,
    writer: &GraphWriter,
    pages: &dyn GeneratedMarkdown,
    project: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_collected_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    let graph = model::Graph::read(dataset, &view).await?;
    let revision = format!("data-elements-v2:{snapshot}");
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            project,
            &revision,
            Stage::Document,
        )
        .await?;
    if let Err(error) =
        write(&mut stream, pages, &graph, project, &revision).await
    {
        stream.abort().await?;
        return Err(error);
    }
    stream.complete().await
}

async fn write(
    stream: &mut ContributionStream,
    pages: &dyn GeneratedMarkdown,
    graph: &model::Graph,
    project: &str,
    revision: &str,
) -> Result<()> {
    if graph.is_empty() {
        return Ok(());
    }
    let overview = identity("data-elements-index", &[project]);
    let mut elements: Vec<_> = graph.elements.keys().collect(); // bounded by MAX_ELEMENTS.
    elements.sort_by(|left, right| {
        graph
            .title(left)
            .cmp(graph.title(right))
            .then(left.cmp(right))
    });
    Page {
        id:    &overview,
        title: TITLE,
        route: markdown::INDEX_ROUTE,
        body:  markdown::inventory(graph, &elements)?,
    }
    .write(stream, pages, project, revision)
    .await?;
    stream
        .write(Quad::new(
            overview.clone(),
            NamedNode::new_unchecked(
                crate::publication::core::namespace::RDF_TYPE,
            ),
            term("SectionIndexPage"),
            GraphName::DefaultGraph,
        ))
        .await?;

    for element in elements {
        let id = identity("data-element-detail", &[
            project,
            element.as_str(),
        ]);
        let route = markdown::route(element);
        Page {
            id:    &id,
            title: graph.title(element),
            route: &route,
            body:  markdown::detail(graph, element)?,
        }
        .write(stream, pages, project, revision)
        .await?;
        stream
            .write(Quad::new(
                id.clone(),
                term("parentTopic"),
                overview.clone(),
                GraphName::DefaultGraph,
            ))
            .await?;
        stream
            .write(Quad::new(
                id,
                NamedNode::new_unchecked(format!("{}subject", query::DCT)),
                element.clone(),
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    Ok(())
}

struct Page<'a> {
    id:    &'a NamedNode,
    title: &'a str,
    route: &'a str,
    body:  String,
}

impl Page<'_> {
    async fn write(
        self,
        stream: &mut ContributionStream,
        pages: &dyn GeneratedMarkdown,
        project: &str,
        revision: &str,
    ) -> Result<()> {
        let path = format!("{}index.md", self.route);
        pages
            .page(project, PROCESSOR, GeneratedPage {
                source:   self.id.as_str(),
                id:       self.id,
                path:     &path,
                title:    self.title,
                route:    self.route,
                body:     self.body,
                revision: revision.to_owned(),
            })?
            .produce(stream)
            .await?;
        stream
            .write(Quad::new(
                self.id.clone(),
                term("section"),
                term("DataElementsSection"),
                GraphName::DefaultGraph,
            ))
            .await?;
        Ok(())
    }
}
