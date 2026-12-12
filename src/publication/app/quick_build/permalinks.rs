//! Routes a site overlay pins for source files: `ga:filePermalink [
//! ga:sourcePath "vocab/core.ttl" ; ga:permalink "/core/" ]`. A pinned
//! route outlasts any change to the file's content or to the generated
//! route scheme. A `ga:slug` stated on an ontology or concept scheme IRI
//! names its slug.
use {
    super::rdf_sources::RdfSource,
    crate::publication::core::{
        dataset::Dataset,
        namespace::term,
        page::route,
        pdf_name::Slug,
        view::RevisionView,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most permalinks one overlay declares.
const MAX_PERMALINKS: usize = 4096;

/// The pinned route of each source path, and the declared slug of each
/// naming IRI.
#[derive(Default)]
pub(super) struct Permalinks {
    // bounded: MAX_PERMALINKS.
    routes: BTreeMap<String, String>,
    // bounded: one per collected model file.
    slugs:  BTreeMap<NamedNode, Slug>,
}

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
        Ok(Self {
            routes: permalinks,
            slugs:  Self::slugs(dataset, view, sources).await?,
        })
    }

    /// The `ga:slug` declared for the naming IRI of each model file.
    async fn slugs(
        dataset: &Dataset,
        view: &RevisionView,
        sources: &[RdfSource],
    ) -> Result<BTreeMap<NamedNode, Slug>> {
        let roots: Vec<String> = sources
            .iter()
            .filter_map(|source| source.model.as_ref()?.1.as_ref())
            .map(ToString::to_string)
            .collect();
        let mut slugs = BTreeMap::new();
        if roots.is_empty() {
            return Ok(slugs);
        }
        let mut rows = dataset
            .select(format!(
                "SELECT ?root ?slug WHERE {{ VALUES ?root {{ {} }} {} }}",
                roots.join(" "),
                view.pattern(&format!("?root {} ?slug", term("slug")), 0)
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let (Term::NamedNode(root), Term::Literal(slug)) =
                (&row["root"], &row["slug"])
            else {
                bail!("a ga:slug of an ontology must be a literal")
            };
            let slug = Slug::try_new(slug.value())?;
            if let Some(other) = slugs.insert(root.clone(), slug) {
                bail!("{root} has more than one ga:slug ({other})");
            }
        }
        Ok(slugs)
    }

    /// The slug declared for the ontology or concept scheme `root`.
    pub(super) fn slug(&self, root: &NamedNode) -> Option<&Slug> {
        self.slugs.get(root)
    }

    /// The pinned route of the file at `relative`.
    pub(super) fn get(&self, relative: &str) -> Option<&str> {
        self.routes.get(relative).map(String::as_str)
    }
}
