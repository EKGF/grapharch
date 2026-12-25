//! Writing the landing pages as one generated contribution.
use {
    super::overview::Overview,
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        chapter::{ChapterCatalogue, ChapterInventory},
        dataset::{Dataset, Stage, identity},
        documentor::Documentor,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{GraphName, NamedNode, Quad},
    sha2::{Digest, Sha256},
};

const PROCESSOR: &str = "urn:grapharch:site-section-landings";

/// Write a landing page for every chapter whose sections have pages,
/// replacing the previous landing pages of `project`.
pub struct ChapterLandingDocumentor<'a> {
    dataset: &'a Dataset,
    pages:   &'a dyn GeneratedMarkdown,
    project: &'a str,
}

impl<'a> ChapterLandingDocumentor<'a> {
    /// Document `project` from what `dataset` holds, writing pages with
    /// `pages`.
    pub fn new(
        dataset: &'a Dataset,
        pages: &'a dyn GeneratedMarkdown,
        project: &'a str,
    ) -> Self {
        Self { dataset, pages, project }
    }
}

#[async_trait]
impl Documentor for ChapterLandingDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project } = *self;
        let snapshot = dataset.snapshot_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot);
        let catalogue = ChapterCatalogue::read(&view).await?;
        let inventory = ChapterInventory::read(&view, &catalogue).await?;
        let overviews = Overview::read(&view, &catalogue, &inventory).await?;
        let mut bodies = Vec::new(); // bounded: one body per declared chapter.
        let mut hash = Sha256::new();
        for overview in &overviews {
            let body = overview.markdown()?;
            hash.update(overview.chapter.iri.as_str().as_bytes());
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
                write(
                    &mut stream,
                    pages,
                    project,
                    &revision,
                    overview,
                    body,
                )
                .await?;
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

async fn write(
    stream: &mut ContributionStream,
    pages: &dyn GeneratedMarkdown,
    project: &str,
    revision: &str,
    overview: &Overview<'_>,
    body: String,
) -> Result<()> {
    let chapter = overview.chapter;
    let id = identity("section-landing", &[
        project,
        chapter.iri.as_str(),
    ]);
    pages
        .page(project, PROCESSOR, GeneratedPage {
            source: id.as_str(),
            id: &id,
            path: &chapter.route.index_path(),
            title: &chapter.label,
            route: chapter.route.as_str(),
            body,
            revision: revision.to_owned(),
        })?
        .produce(stream)
        .await?;
    let mut quads = vec![
        // bounded: three facts and one per section.
        quad(
            &id,
            NamedNode::new_unchecked(RDF_TYPE),
            term("ChapterLandingPage"),
        ),
        quad(
            &id,
            term("chapter"),
            chapter.iri.as_named_node().clone(),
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
