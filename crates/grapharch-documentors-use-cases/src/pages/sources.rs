//! Which file of the repository a statement was collected from.
use {
    super::vocabulary::FILE_PATH,
    anyhow::Result,
    grapharch_core::{
        MARKDOWN_DESCRIPTION,
        dataset::{CONTROL, Dataset},
        namespace::term,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// The path of each collected file by the source it was read from.
pub(super) struct Sources {
    // bounded: one per collected file.
    files: BTreeMap<String, String>,
    /// What every source starts with, before the path in the repository.
    root:  Option<String>,
}

impl Sources {
    pub(super) async fn read(view: &RevisionView) -> Result<Self> {
        let page = term("sourcePath");
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?source ?property ?path WHERE {{ VALUES \
                 ?property {{ <{FILE_PATH}> {page} }} {} {} }} ORDER BY \
                 ?source ?property ?path",
                view.pattern("?file ?property ?path", 0),
                Self::collected()
            ))
            .await?;
        let mut files = BTreeMap::new(); // bounded: one per collected file.
        while let Some(row) = rows.next().await? {
            if let (Term::Literal(source), Term::Literal(path)) =
                (&row["source"], &row["path"])
            {
                files
                    .entry(source.value().to_owned())
                    .or_insert_with(|| path.value().to_owned());
            }
        }
        let root =
            files.iter().find_map(|(source, path): (&String, &String)| {
                source.strip_suffix(path.as_str()).map(str::to_owned)
            });
        Ok(Self { files, root })
    }

    /// The pattern that binds `?source` to the source of the statement that
    /// the logical pattern 0 matches.
    pub(super) fn collected() -> String {
        format!(
            "GRAPH <{CONTROL}> {{ {} ?_attempt0 {} \"collect\" ; {} ?source }}",
            Dataset::logical_attempt(0),
            term("stage"),
            term("source")
        )
    }

    /// The path of `source` in the repository, or `source` itself when it is
    /// outside of it.
    pub(super) fn path<'a>(&'a self, source: &'a str) -> &'a str {
        self.files.get(source).map_or_else(
            || {
                self.root
                    .as_deref()
                    .and_then(|root| source.strip_prefix(root))
                    .unwrap_or(source)
            },
            String::as_str,
        )
    }

    /// The path of the file that states the Markdown description of each
    /// resource, from which its relative links lead.
    pub(super) async fn of_markdown(
        &self,
        view: &RevisionView,
    ) -> Result<BTreeMap<NamedNode, String>> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?subject ?source WHERE {{ {} {} }} ORDER BY \
                 ?subject ?source",
                view.pattern(
                    &format!("?subject <{MARKDOWN_DESCRIPTION}> ?text"),
                    0
                ),
                Self::collected()
            ))
            .await?;
        let mut paths = BTreeMap::new(); // bounded: the described resources.
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(subject), Term::Literal(source)) =
                (&row["subject"], &row["source"])
            {
                paths
                    .entry(subject.clone())
                    .or_insert_with(|| self.path(source.value()).to_owned());
            }
        }
        Ok(paths)
    }
}
