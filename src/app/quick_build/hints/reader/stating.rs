//! State what refines a website about the publication that has it.
use {
    super::{
        super::{
            super::imported::ImportedHints,
            files::HintFile,
            inspection::PROCESSOR,
            merge::Publication,
            refining::Refining,
            theme::UnbasedTheme,
            uncollected::Uncollected,
        },
        SiteHints,
    },
    anyhow::Result,
    grapharch_core::{
        dataset::Stage,
        theme::Builtin,
        view::RevisionView,
        website_address::WebsiteAddress,
        writer::GraphWriter,
    },
    grapharch_documentor_support::quads::title_quad,
    std::path::PathBuf,
};

impl SiteHints {
    /// State the hints about the inferred `publication`, whose sources and
    /// hint files `view` holds. `content` is what the website collects as
    /// content. An import has its title and address from here too.
    pub(in crate::app::quick_build) async fn refine(
        &self,
        view: &RevisionView,
        writer: &GraphWriter,
        publication: Publication<'_>,
        content: &[PathBuf],
        imported: Option<&ImportedHints<'_>>,
    ) -> Result<()> {
        let places = HintFile::places(&self.files);
        let merged = Refining::of(view, &places)
            .await?
            .merged(view, &places, self.tool_rules().as_ref())
            .await?;
        let project = publication.project.as_str();
        let uncollected = Uncollected::of(view, &merged).await?;
        if !uncollected.is_empty() {
            for file in self.collected(content) {
                file.collector(
                    project,
                    PROCESSOR,
                    Some(uncollected.resources()),
                )?
                .collect(writer)
                .await?;
            }
        }
        let mut quads = merged.refining(publication, &uncollected);
        if let Some(theme) = UnbasedTheme::of(view, &merged).await? {
            let base = match imported.and_then(|imported| imported.theme) {
                Some(base) if view.has_type(base, "Theme").await? => {
                    base.clone()
                },
                _ => Builtin::Repository.iri(),
            };
            quads.push(theme.refining(base));
        }
        if let (Some(_), Some(settings)) = (imported, self.settings()) {
            quads.extend(
                settings
                    .title()
                    .map(|title| title_quad(publication.project, title)),
            );
            quads.extend(settings.address().map(|address| {
                WebsiteAddress::statement(publication.target, address)
            }));
        }
        // A website without hints has the same graph as it had.
        if quads.is_empty() {
            return Ok(());
        }
        let mut stream = writer
            .begin_stage(
                project,
                PROCESSOR,
                project,
                "site-hints-v1",
                Stage::Collect,
            )
            .await?;
        for quad in quads {
            stream.write(quad).await?;
        }
        stream.complete().await
    }
}
