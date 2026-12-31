//! The pages that a website goes on without, because their files could not be
//! read.
use {
    anyhow::Result,
    grapharch_core::{
        dataset::{CONTROL, Dataset},
        issue_kind::IssueKind,
        namespace::{shacl, term},
        page::{PageFormat, route},
        view::RevisionView,
    },
    oxrdf::Term,
    std::{collections::BTreeSet, path::Path},
};

/// The paths of these files, each with a `collection-failed` issue.
// bounded: the pages of the website.
pub(super) struct LeftOutPages(BTreeSet<String>);

impl LeftOutPages {
    pub(super) async fn read(view: &RevisionView) -> Result<Self> {
        // One attempt at such a file wrote both its issue and its path, in a
        // graph for each.
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?path WHERE {{ {} GRAPH <{CONTROL}> {{ {} \
                 ?_physical1 {} ?_attempt0 }} {} }}",
                view.pattern(
                    &format!(
                        "?issue {} {}",
                        shacl("sourceConstraintComponent"),
                        IssueKind::for_code("collection-failed").iri(),
                    ),
                    0
                ),
                Dataset::logical_attempt(0),
                term("attempt"),
                view.pattern(&format!("?file {} ?path", term("sourcePath")), 1),
            ))
            .await?;
        let mut paths = BTreeSet::new(); // bounded: the pages of the website.
        while let Some(row) = rows.next().await? {
            if let Term::Literal(path) = &row["path"] {
                paths.insert(path.value().to_owned());
            }
        }
        Ok(Self(paths))
    }

    pub(super) fn is_empty(&self) -> bool { self.0.is_empty() }

    pub(super) fn contains(&self, path: &str) -> bool { self.0.contains(path) }

    /// The Markdown file whose page was the home page.
    pub(super) fn home(&self) -> Option<&str> {
        self.0.iter().map(String::as_str).find(|path| {
            PageFormat::of(Path::new(path)) == Some(PageFormat::Markdown) &&
                route(path, None).is_ok_and(|route| route.is_empty())
        })
    }
}
