//! Resolve the custom chapters of one configured website.
use {
    super::{
        declaration::Declarations,
        placement::{AuthoredPage, Placement},
    },
    crate::publication::core::{
        chapter::ChapterCatalogue,
        dataset::{Dataset, Stage},
        site_issue::SiteIssue,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::Result,
    oxrdf::NamedNode,
};

const PROCESSOR: &str = "urn:grapharch:custom-chapters";

/// The custom chapters of a configured website.
pub(in crate::publication::app::website) struct CustomChapters;

impl CustomChapters {
    /// Accept the website's chapter declarations, place their pages and
    /// record the resolved facts; every problem joins `issues`.
    pub(in crate::publication::app::website) async fn bind(
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &NamedNode,
        issues: &mut Vec<SiteIssue>,
    ) -> Result<()> {
        let snapshot = dataset.snapshot_for(project.as_str()).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        let catalogue = ChapterCatalogue::read(&view).await?;
        let (pages, routes) = AuthoredPage::read(&view).await?;
        let mut declarations = Declarations { view: &view, issues };
        let mut chapters = declarations.chapters(&catalogue).await?;
        if chapters.is_empty() {
            // Sections of no declared chapter are still reported.
            declarations.sections(&chapters).await?;
            return Ok(());
        }
        let sections = declarations.sections(&chapters).await?;
        let builtin: Vec<String> = catalogue
            .chapters()
            .iter()
            .map(|chapter| chapter.route.as_str().to_owned())
            .collect(); // bounded: the chapter budget.
        let landings = Placement::landings(
            &mut chapters,
            &sections,
            &pages,
            &builtin,
            &routes,
            issues,
        )?;
        let quads = Placement {
            project,
            chapters: &chapters,
            sections: &sections,
            landings: &landings,
        }
        .quads(&pages, issues);
        let mut stream = writer
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                project.as_str(),
                snapshot.as_str(),
                Stage::Document,
            )
            .await?;
        for quad in quads {
            if let Err(error) = stream.write(quad).await {
                stream.abort().await?;
                return Err(error);
            }
        }
        stream.complete().await
    }
}
