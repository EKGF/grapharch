//! Writing the landing pages as one generated contribution.
use {
    super::overview::Overview,
    crate::publication::{
        RDF_TYPE,
        collect::{Collector, GeneratedPage, MarkdownFile},
        dataset::{Dataset, Stage, identity},
        site_section::{SectionCatalogue, SectionInventory},
        term,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    anyhow::Result,
    oxrdf::{GraphName, NamedNode, Quad},
    sha2::{Digest, Sha256},
};

const PROCESSOR: &str = "urn:grapharch:site-section-landings";

/// Write a landing page for every section whose subsections have pages,
/// replacing the previous landing pages of `project`.
pub(crate) async fn document(
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
) -> Result<()> {
    let snapshot = dataset.snapshot_for(project).await?;
    let view = RevisionView::new(dataset.clone(), snapshot);
    let catalogue = SectionCatalogue::read(&view).await?;
    let inventory = SectionInventory::read(&view, &catalogue).await?;
    let overviews = Overview::read(&view, &catalogue, &inventory).await?;
    let mut bodies = Vec::new(); // bounded: one body per declared section.
    let mut hash = Sha256::new();
    for overview in &overviews {
        let body = overview.markdown()?;
        hash.update(overview.section.iri.as_str().as_bytes());
        hash.update((body.len() as u64).to_le_bytes());
        hash.update(body.as_bytes());
        for index in overview.indexes() {
            hash.update(index.as_str().as_bytes());
        }
        bodies.push(body);
    }
    let revision = format!(
        "site-section-landings-v1:{}",
        hex::encode(hash.finalize())
    );
    let mut stream = writer
        .begin_stage(
            project,
            PROCESSOR,
            project,
            &revision,
            Stage::Document,
        )
        .await?;
    let result: Result<()> = async {
        for (overview, body) in overviews.iter().zip(bodies) {
            write(&mut stream, project, &revision, overview, body).await?;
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

async fn write(
    stream: &mut ContributionStream,
    project: &str,
    revision: &str,
    overview: &Overview<'_>,
    body: String,
) -> Result<()> {
    let section = overview.section;
    let id = identity("section-landing", &[
        project,
        section.iri.as_str(),
    ]);
    MarkdownFile::generated(project, PROCESSOR, GeneratedPage {
        source: id.as_str(),
        id: &id,
        path: &section.route.index_path(),
        title: &section.label,
        route: section.route.as_str(),
        body,
        revision: revision.to_owned(),
    })?
    .produce(stream)
    .await?;
    let mut quads = vec![
        // bounded: three facts and one per subsection.
        quad(
            &id,
            NamedNode::new_unchecked(RDF_TYPE),
            term("SectionLandingPage"),
        ),
        quad(
            &id,
            term("siteSection"),
            section.iri.as_named_node().clone(),
        ),
    ];
    for index in overview.indexes() {
        quads.push(quad(index, term("parentTopic"), id.clone()));
    }
    for quad in quads {
        stream.write(quad).await?;
    }
    Ok(())
}

fn quad(subject: &NamedNode, predicate: NamedNode, object: NamedNode) -> Quad {
    Quad::new(
        subject.clone(),
        predicate,
        object,
        GraphName::DefaultGraph,
    )
}
