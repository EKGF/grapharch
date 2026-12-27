//! Which website target of a project is the site that a build publishes.
use {
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        definitions::Renderer,
        view::RevisionView,
        website_address::WebsiteAddress,
    },
    oxrdf::{NamedNode, Term},
};

/// Most targets of one project.
pub(super) const MAX_TARGETS: usize = 16;

/// The website target that the generated site stands for.
///
/// A website that declares it contains other targets (`ga:containsTarget`)
/// is that target, and so is one of a project without other outputs. A
/// website beside specifications that it doesn't contain is one more output.
/// Of several, one with an address comes before one without, and then the
/// first by IRI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app::quick_build) struct SiteTarget {
    iri:       NamedNode,
    addressed: bool,
    contains:  bool,
}

impl SiteTarget {
    /// The site of `project`, when it has one.
    pub(in crate::app::quick_build) async fn of(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Option<Self>> {
        let addressed =
            WebsiteAddress::stated_by(view, project).await?.is_some();
        let website = Term::from(Renderer::Website.iri());
        let mut websites = Vec::new(); // bounded: MAX_TARGETS.
        let mut only_websites = true;
        let mut read = 0_usize;
        let mut rows = view.objects(project, "target").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(target) = &row["value"] else {
                bail!("{project} ga:target must name an IRI")
            };
            read += 1;
            ensure!(
                read <= MAX_TARGETS,
                "{project} declares more than {MAX_TARGETS} targets"
            );
            if view.optional(target, "renderer").await?.as_ref() ==
                Some(&website)
            {
                websites.push(Self::read(view, target, addressed).await?);
            } else {
                only_websites = false;
            }
        }
        Ok(websites
            .into_iter()
            .filter(|site| site.contains || only_websites)
            .min_by(|a, b| {
                (!a.contains, !a.addressed, &a.iri).cmp(&(
                    !b.contains,
                    !b.addressed,
                    &b.iri,
                ))
            }))
    }

    async fn read(
        view: &RevisionView,
        target: &NamedNode,
        addressed: bool,
    ) -> Result<Self> {
        let mut contained = view.objects(target, "containsTarget").await?;
        let contains = match contained.next().await? {
            None => false,
            Some(row) if matches!(row["value"], Term::NamedNode(_)) => true,
            Some(_) => bail!("{target} ga:containsTarget must name an IRI"),
        };
        Ok(Self {
            iri: target.clone(),
            addressed: addressed ||
                WebsiteAddress::stated_by(view, target).await?.is_some() ||
                WebsiteAddress::formerly_stated_by(view, target)
                    .await?
                    .is_some(),
            contains,
        })
    }

    pub(in crate::app::quick_build) fn iri(&self) -> &NamedNode { &self.iri }

    /// Whether its project or the target itself states its address.
    pub(in crate::app::quick_build) fn is_addressed(&self) -> bool {
        self.addressed
    }
}

#[cfg(test)]
mod tests;
