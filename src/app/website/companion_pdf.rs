//! The fact that says where the website's own PDF is published, so that the
//! output plan names the file that the renderer writes. It has another name
//! when an authored page or file has its address. A name with a version
//! changes with every release, so a copy has the name without it.
use {
    super::page_addresses::TakenAddresses,
    anyhow::{Context, Result},
    grapharch_core::{
        dataset::{Dataset, Stage},
        definitions::Renderer,
        placed_address::PlacedAddress,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_planner::outputs::PairedPdf,
    grapharch_renderers_website::companion_pdf::name,
    oxrdf::NamedNode,
};

const PROCESSOR: &str = "urn:grapharch:website-pdf";

/// Record the address of the PDF of `target`, if the website has one.
pub(super) async fn place(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    target: &NamedNode,
    taken: &TakenAddresses,
) -> Result<()> {
    let snapshot = dataset.snapshot_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot.clone());
    if PairedPdf::read(&view, target, Renderer::Website).await? ==
        PairedPdf::Omitted
    {
        return Ok(());
    }
    let name = name(&view, &NamedNode::new(project)?, target).await?;
    let usual = name.file_name();
    let stem = usual.strip_suffix(".pdf").unwrap_or(&usual);
    // Each address that is taken has one of these names at most, so at least
    // one of them is free.
    let published = std::iter::once(usual.clone())
        .chain(
            (2..=taken.len() + 2).map(|number| format!("{stem}-{number}.pdf")),
        )
        .find(|name| !taken.has_file(name))
        .with_context(|| format!("no free name beside {usual}"))?;
    // An authored file that has the stable name keeps it.
    let stable = name.stable().filter(|name| !taken.has_file(name));
    let revision = format!("website-pdf-v3:{usual}:{published}:{stable:?}");
    let address = PlacedAddress::new(usual, published);
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            target.as_str(),
            &revision,
            Stage::Document,
        )
        .await?;
    for quad in address.quads(&PlacedAddress::website_pdf(target)) {
        stream.write(quad).await?;
    }
    if let Some(stable) = stable {
        let copy = PlacedAddress::new(stable.clone(), stable);
        for quad in copy.quads(&PlacedAddress::stable_website_pdf(target)) {
            stream.write(quad).await?;
        }
    }
    stream.complete().await
}
