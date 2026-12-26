//! The fact that says where the website's own PDF is published, so that the
//! output plan names the file that the renderer writes.
use {
    anyhow::Result,
    grapharch_core::{
        dataset::{Dataset, Stage},
        definitions::Renderer,
        namespace::term,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_planner::outputs::{PairedPdf, companion_pdf},
    grapharch_renderers_website::companion_pdf::file_name,
    oxrdf::{GraphName, Literal, NamedNode, Quad},
};

const PROCESSOR: &str = "urn:grapharch:website-pdf";

/// Record the address of the PDF of `target`, if the website has one.
pub(super) async fn place(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &NamedNode,
) -> Result<()> {
    let snapshot = dataset.snapshot_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    if PairedPdf::read(&view, target, Renderer::Website).await? ==
        PairedPdf::Omitted
    {
        return Ok(());
    }
    let name = file_name(&view, &NamedNode::new(project)?, target).await?;
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            target.as_str(),
            &format!("website-pdf-v1:{name}"),
            Stage::Document,
        )
        .await?;
    stream
        .write(Quad::new(
            companion_pdf(target),
            term("route"),
            Literal::new_simple_literal(name),
            GraphName::DefaultGraph,
        ))
        .await?;
    stream.complete().await
}
