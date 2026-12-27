//! Follow every link that spells out an address of the website.
use {
    super::{
        super::catalog::Catalog,
        beside::Beside,
        findings::Findings,
        link::LinkReader,
        published::{Place, Published},
    },
    anyhow::Result,
    grapharch_core::output::OutputAddress,
    grapharch_render_engine::{later_links::OwnLink, model::Plan},
    std::path::Path,
};

/// The links of the website's pages to its own address.
pub(in super::super) struct OwnLinks<'a> {
    plan:    &'a Plan,
    catalog: &'a Catalog,
    beside:  Beside,
}

impl<'a> OwnLinks<'a> {
    pub(in super::super) async fn read(
        plan: &'a Plan,
        catalog: &'a Catalog,
    ) -> Result<Self> {
        Ok(Self {
            plan,
            catalog,
            beside: Beside::read(plan, catalog).await?,
        })
    }

    /// Report the links that lead to none of `files` and `redirects`, or to a
    /// heading that a page in `stage` does not have. Returns those to what the
    /// build writes after the website.
    // bounded: the recorded references of the website.
    pub(in super::super) async fn check<'f>(
        &self,
        files: impl Iterator<Item = &'f str>,
        redirects: impl Iterator<Item = &'f str>,
        stage: &Path,
    ) -> Result<Vec<OwnLink>> {
        let links = LinkReader::all(self.catalog)?;
        let mut later = Vec::new(); // bounded: as the result.
        if links.is_empty() {
            return Ok(later);
        }
        let planned = self.planned().await?;
        let mut published = Published::new(files, redirects);
        published.plan(planned.iter().map(String::as_str));
        let mut findings = Findings::default();
        for link in links {
            match published.at(&link.path) {
                Place::Redirect => {},
                Place::Planned => {
                    if !self.beside.states(&link.path) {
                        later.push(link);
                    }
                },
                Place::File(file) => findings.page(link, file),
                Place::Missing(missing) => {
                    if let Some(target) = self.catalog.unbuilt.at(&link.path) {
                        findings.unbuilt(link, target);
                    } else if !self.beside.has(&link.path, &missing) {
                        findings.missing(link, missing);
                    }
                },
            }
        }
        findings.report(stage, &self.catalog.issues).await?;
        Ok(later)
    }

    /// What the build publishes beneath the website, by its path there.
    // bounded: the build's outputs.
    async fn planned(&self) -> Result<Vec<String>> {
        let site = OutputAddress::directory(&self.plan.destination)?;
        Ok(
            OutputAddress::planned(&self.plan.dataset, &self.plan.project)
                .await?
                .iter()
                .filter_map(|output| {
                    output.as_str().strip_prefix(site.as_str())
                })
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }
}
