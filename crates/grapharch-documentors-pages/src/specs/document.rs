//! Writing the Specs pages, or the Specs tab's shortcut to a single edition,
//! as one generated contribution.
use {
    super::{layout::Layout, model::Specifications, page::CardPage},
    anyhow::{Context, Result},
    async_trait::async_trait,
    grapharch_core::{
        GeneratedMarkdown,
        GeneratedPage,
        chapter::{ChapterCatalogue, ChapterIri},
        dataset::{Dataset, Stage, identity},
        documentor::Documentor,
        namespace::{RDF_TYPE, term},
        site_issue::SiteIssue,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
};

const PROCESSOR: &str = "urn:grapharch:specs-section";

/// Write the Specs chapter of `project` from its published specifications.
pub struct SpecificationListDocumentor<'a> {
    dataset: &'a Dataset,
    pages:   &'a dyn GeneratedMarkdown,
    project: &'a str,
}

impl<'a> SpecificationListDocumentor<'a> {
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
impl Documentor for SpecificationListDocumentor<'_> {
    async fn document(&self, writer: &GraphWriter) -> Result<()> {
        let Self { dataset, pages, project } = *self;
        let snapshot = dataset.snapshot_for(project).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let specifications = Specifications::read(&view).await?;
        let issues = specifications
            .issues()
            .iter()
            .map(|issue| (issue.clone(), NamedNode::new_unchecked(project)))
            .collect::<Vec<_>>(); // bounded: MAX_SPECIFICATIONS.
        SiteIssue::record(
            grapharch_core::site_issue::IssueRecorder::Specifications,
            &issues,
            dataset,
            writer,
            project,
        )
        .await?;
        if specifications.is_empty() {
            return Ok(());
        }
        let catalogue = ChapterCatalogue::read(&view).await?;
        let label = catalogue
            .chapter(&ChapterIri::specs())
            .context("the chapter catalogue lacks ga:SpecsChapter")?
            .label
            .clone();
        let layout = Layout::of(&specifications, &label)?;
        let mut hash = Sha256::new();
        match &layout {
            Layout::Absent => return Ok(()),
            Layout::Direct(route) => hash.update(route.as_str().as_bytes()),
            Layout::Pages { landing, editions } => {
                for page in std::iter::once(landing).chain(editions) {
                    hash.update(page.route.as_bytes());
                    hash.update((page.body.len() as u64).to_le_bytes());
                    hash.update(page.body.as_bytes());
                }
            },
        }
        let revision = format!(
            "specs-section-v1:{}",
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
        let result = async {
            write(&mut stream, pages, project, &revision, &layout).await?;
            super::data_links::write(
                &mut stream,
                project,
                (&view, &snapshot),
                &specifications,
            )
            .await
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
    layout: &Layout,
) -> Result<()> {
    let specs = ChapterIri::specs().as_named_node().clone();
    match layout {
        Layout::Absent => {},
        Layout::Direct(route) => {
            let shortcut =
                identity("section-shortcut", &[project, specs.as_str()]);
            for (predicate, object) in [
                (
                    NamedNode::new_unchecked(RDF_TYPE),
                    Term::from(term("ChapterShortcut")),
                ),
                (term("chapter"), specs.clone().into()),
                (
                    term("editionRoute"),
                    Literal::new_simple_literal(route.as_str()).into(),
                ),
            ] {
                stream.write(quad(&shortcut, predicate, object)).await?;
            }
        },
        Layout::Pages { landing, editions } => {
            let landing_id =
                identity("section-landing", &[project, specs.as_str()]);
            produce(
                stream,
                pages,
                project,
                revision,
                &landing_id,
                landing,
            )
            .await?;
            stream
                .write(quad(
                    &landing_id,
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("ChapterLandingPage").into(),
                ))
                .await?;
            for page in editions {
                let id = identity("specs-editions", &[project, &page.route]);
                produce(stream, pages, project, revision, &id, page).await?;
                stream
                    .write(quad(
                        &id,
                        term("parentTopic"),
                        landing_id.clone().into(),
                    ))
                    .await?;
            }
        },
    }
    Ok(())
}

/// One Specs page with its section, and every edition link it makes as a
/// retained reference.
async fn produce(
    stream: &mut ContributionStream,
    pages: &dyn GeneratedMarkdown,
    project: &str,
    revision: &str,
    id: &NamedNode,
    page: &CardPage,
) -> Result<()> {
    pages
        .page(project, PROCESSOR, GeneratedPage {
            source: id.as_str(),
            id,
            path: &format!("{}index.md", page.route),
            title: &page.title,
            route: &page.route,
            body: page.body.clone(),
            revision: revision.to_owned(),
        })?
        .produce(stream)
        .await?;
    stream
        .write(quad(
            id,
            term("chapter"),
            ChapterIri::specs().as_named_node().clone().into(),
        ))
        .await?;
    for link in &page.links {
        let reference = identity("specs-edition-link", &[id.as_str(), link]);
        for (subject, predicate, object) in [
            (
                id.clone(),
                term("reference"),
                Term::from(reference.clone()),
            ),
            (
                reference.clone(),
                NamedNode::new_unchecked("http://purl.org/dc/terms/identifier"),
                Literal::new_simple_literal(link).into(),
            ),
            (
                reference,
                term("url"),
                Literal::new_simple_literal(link).into(),
            ),
        ] {
            stream.write(quad(&subject, predicate, object)).await?;
        }
    }
    Ok(())
}

fn quad(subject: &NamedNode, predicate: NamedNode, object: Term) -> Quad {
    Quad::new(
        subject.clone(),
        predicate,
        object,
        GraphName::DefaultGraph,
    )
}
