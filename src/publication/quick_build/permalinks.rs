//! Routes a site overlay pins for source files: `ga:filePermalink [
//! ga:sourcePath "vocab/core.ttl" ; ga:permalink "/core/" ]`. A pinned
//! route outlasts any change to the file's content or to the generated
//! route scheme.
use {
    super::rdf_sources::RdfSource,
    crate::publication::{
        collect::page::route,
        dataset::Dataset,
        term,
        view::RevisionView,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::Term,
    std::collections::BTreeMap,
};

/// Most permalinks one overlay declares.
const MAX_PERMALINKS: usize = 4096;

/// The pinned route of each source path.
#[derive(Default)]
pub(super) struct Permalinks(BTreeMap<String, String>);

impl Permalinks {
    /// The permalinks declared in the revision. Each names a collected RDF
    /// file with a page, once, with a valid route.
    pub(super) async fn read(
        dataset: &Dataset,
        view: &RevisionView,
        sources: &[RdfSource],
    ) -> Result<Self> {
        let mut rows = dataset
            .select(format!(
                "SELECT ?entry ?path ?link WHERE {{ {} }} ORDER BY ?path \
                 LIMIT {}",
                view.pattern(
                    &format!(
                        "?overlay {} ?entry . ?entry {} ?path ; {} ?link",
                        term("filePermalink"),
                        term("sourcePath"),
                        term("permalink")
                    ),
                    0
                ),
                MAX_PERMALINKS + 1
            ))
            .await?;
        let mut permalinks = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            let (Term::Literal(path), Term::Literal(link)) =
                (&row["path"], &row["link"])
            else {
                bail!(
                    "a ga:filePermalink entry's ga:sourcePath and \
                     ga:permalink must be literals"
                )
            };
            ensure!(
                permalinks.len() < MAX_PERMALINKS,
                "the site overlay declares more than {MAX_PERMALINKS} \
                 permalinks"
            );
            let path = path.value();
            ensure!(
                sources
                    .iter()
                    .any(|source| source.relative == path && source.has_page()),
                "ga:permalink {} names {path}, which is not a collected RDF \
                 file with a page",
                link.value()
            );
            let pinned = route("index.md", Some(link.value()))?;
            ensure!(
                !pinned.is_empty(),
                "ga:permalink of {path} cannot claim the website root"
            );
            if let Some(other) = permalinks.insert(path.to_owned(), pinned) {
                bail!("{path} has more than one ga:permalink ({other})");
            }
        }
        Ok(Self(permalinks))
    }

    /// The pinned route of the file at `relative`.
    pub(super) fn get(&self, relative: &str) -> Option<&str> {
        self.0.get(relative).map(String::as_str)
    }
}
