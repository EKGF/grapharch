//! The title a configured website's generated specifications name as
//! their publisher.
use {
    crate::publication::core::{site_issue::SiteIssue, view::RevisionView},
    anyhow::Result,
    oxrdf::{NamedNode, Term},
};

const DCT_TITLE: &str = "http://purl.org/dc/terms/title";
/// The publisher a site without a `dct:title` names.
const FALLBACK_TITLE: &str = "Untitled website";

/// The Data chapter's site title of one configured website target.
pub(super) struct DataChapter;

impl DataChapter {
    /// The website's title, which names the publisher of its generated
    /// specifications: the project's `dct:title`, else the target's.
    pub(super) async fn site_title(
        view: &RevisionView,
        project: &NamedNode,
        target: &NamedNode,
        issues: &mut Vec<SiteIssue>,
    ) -> Result<String> {
        let title = NamedNode::new(DCT_TITLE)?;
        for subject in [project, target] {
            if let Some(Term::Literal(value)) =
                view.optional_by(subject, &title).await?
            {
                return Ok(value.value().to_owned());
            }
        }
        issues.push(SiteIssue::MissingSiteTitle {
            fallback: FALLBACK_TITLE.to_owned(),
        });
        Ok(FALLBACK_TITLE.to_owned())
    }
}
