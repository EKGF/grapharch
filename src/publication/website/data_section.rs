//! Whether a configured website shows the Data section. It is shown by
//! default; a profile omits it only by declaring
//! `ga:omitSiteSection ga:DataSection`.
use {
    crate::publication::{term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const DCT_TITLE: &str = "http://purl.org/dc/terms/title";

/// The Data section decision of one configured website target.
pub(super) struct DataSection;

impl DataSection {
    /// Whether the target's profile keeps the Data section. Any other
    /// omitted section is rejected: only Data is collected per target.
    pub(super) async fn shown(
        view: &RevisionView,
        target: &NamedNode,
    ) -> Result<bool> {
        let Some(Term::NamedNode(profile)) =
            view.optional(target, "profile").await?
        else {
            return Ok(true);
        };
        let mut rows = view.objects(&profile, "omitSiteSection").await?;
        let mut shown = true;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(section) = &row["value"] else {
                bail!("ga:omitSiteSection must name a ga:SiteSection")
            };
            ensure!(
                *section == term("DataSection"),
                "ga:omitSiteSection supports only ga:DataSection, not \
                 {section}"
            );
            shown = false;
        }
        Ok(shown)
    }

    /// The website's title, which names the publisher of its generated
    /// specifications: the project's `dct:title`, else the target's.
    pub(super) async fn site_title(
        view: &RevisionView,
        project: &NamedNode,
        target: &NamedNode,
    ) -> Result<String> {
        let title = NamedNode::new(DCT_TITLE)?;
        for subject in [project, target] {
            if let Some(Term::Literal(value)) =
                view.optional_by(subject, &title).await?
            {
                return Ok(value.value().to_owned());
            }
        }
        bail!(
            "{project} and {target} declare no dct:title to name the \
             publisher of the Data section's generated specifications"
        )
    }
}
