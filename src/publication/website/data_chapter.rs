//! Whether a configured website shows the Data chapter. It is shown by
//! default; a profile omits it only by declaring
//! `ga:omitChapter ga:DataChapter`.
use {
    crate::publication::{site_issue::SiteIssue, term, view::RevisionView},
    anyhow::Result,
    oxrdf::{NamedNode, Term},
};

const DCT_TITLE: &str = "http://purl.org/dc/terms/title";
/// The publisher a site without a `dct:title` names.
const FALLBACK_TITLE: &str = "Untitled website";

/// The Data chapter decision of one configured website target.
pub(super) struct DataChapter;

impl DataChapter {
    /// Whether the target's profile keeps the Data chapter. Any other
    /// omitted value is ignored and reported: only Data is collected per
    /// target.
    pub(super) async fn shown(
        view: &RevisionView,
        target: &NamedNode,
        issues: &mut Vec<SiteIssue>,
    ) -> Result<bool> {
        let Some(Term::NamedNode(profile)) =
            view.optional(target, "profile").await?
        else {
            return Ok(true);
        };
        let mut rows = view.objects(&profile, "omitChapter").await?;
        let mut shown = true;
        while let Some(row) = rows.next().await? {
            match &row["value"] {
                Term::NamedNode(section) if *section == term("DataChapter") => {
                    shown = false;
                },
                other => {
                    issues.push(SiteIssue::InvalidOmittedChapter {
                        value: other.to_string(),
                    });
                },
            }
        }
        Ok(shown)
    }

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
