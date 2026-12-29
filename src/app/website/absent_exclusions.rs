//! What a configured website excludes although nothing is there.
use {
    anyhow::Result,
    grapharch_core::{
        dataset::{CONTROL, Dataset},
        namespace::term,
        site_issue::SiteIssue,
        source_discovery::{discovery, exclusions::SourceExclusions},
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

/// The `ga:excludeSourcePath` statements of a project that leave nothing out.
pub(super) struct AbsentExclusions;

impl AbsentExclusions {
    /// The quality issues of `project`, whose files are in `source`.
    // bounded: the capped exclusions of one project, by file.
    pub(super) async fn issues(
        source: &Path,
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Vec<SiteIssue>> {
        // The pages are found beneath the content root, and data and code
        // beneath the source.
        let content = discovery::content_root(source, view, project).await?;
        let pages = SourceExclusions::read(&content, view, project)
            .await?
            .absent()
            .await?;
        if pages.is_empty() {
            return Ok(Vec::new());
        }
        let data = SourceExclusions::read(source, view, project)
            .await?
            .absent()
            .await?;
        let mut issues = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path ?file WHERE {{ {} GRAPH <{CONTROL}> {{ \
                 {} ?_attempt0 {} ?file }} }} ORDER BY ?file ?path",
                view.pattern(
                    &format!("{project} {} ?path", term("excludeSourcePath")),
                    0
                ),
                Dataset::logical_attempt(0),
                term("source")
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::Literal(path), Term::Literal(file)) =
                (&row["path"], &row["file"])
            else {
                continue;
            };
            let excluded = Path::new(path.value());
            if pages.contains(excluded) && data.contains(excluded) {
                issues.push(SiteIssue::absent_exclusion(
                    file.value(),
                    path.value(),
                ));
            }
        }
        Ok(issues)
    }
}
