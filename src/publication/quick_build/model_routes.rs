//! The route of each RDF file page, by the stable route scheme of
//! [`crate::publication::stable_route`]: a `ga:permalink` the overlay gives
//! the file; else, for an ontology or concept scheme, its IRI beneath
//! `data/ontologies/` or `data/taxonomies/`, whatever kind of model the
//! file's content makes it; else the file's whole path beneath its Data
//! subsection. Two files with one route are a [`RouteCollision`].
use {
    super::{
        permalinks::Permalinks,
        rdf_models::ModelKind,
        rdf_sources::RdfSource,
    },
    crate::publication::stable_route::{
        IriSlug,
        ONTOLOGIES,
        SourcePath,
        TAXONOMIES,
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        fmt,
    },
};

const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";

/// Two Data files claiming one route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RouteCollision {
    pub(super) route:  String,
    pub(super) first:  String,
    pub(super) second: String,
}

impl RouteCollision {
    /// The stable diagnostic code of a route collision.
    pub(super) const CODE: &'static str = "colliding-data-route";
}

impl fmt::Display for RouteCollision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: {} and {} would both be published at {} (routes are compared \
             without case, as case-insensitive file systems do); give one \
             file a ga:permalink in the site overlay",
            Self::CODE,
            self.first,
            self.second,
            self.route
        )
    }
}

impl std::error::Error for RouteCollision {}

/// The routes of the RDF file pages that are not the home page.
#[derive(Default)]
pub(super) struct ModelRoutes {
    // bounded: one per collected RDF file.
    routes: BTreeMap<String, String>,
    // bounded: the overlay's permalinks.
    pinned: BTreeSet<String>,
}

impl ModelRoutes {
    /// The route of every model file and of every permalinked file.
    pub(super) async fn read(
        sources: &[RdfSource],
        permalinks: &Permalinks,
    ) -> Result<Self> {
        let mut routes = BTreeMap::new();
        let mut pinned = BTreeSet::new();
        // Each route without case, with the file claiming it.
        let mut claimed: BTreeMap<String, String> = BTreeMap::new();
        for source in sources {
            let route = match (permalinks.get(&source.relative), &source.model)
            {
                (Some(route), _) => {
                    pinned.insert(source.relative.clone());
                    route.to_owned()
                },
                (None, Some((kind, root))) => {
                    Self::model(source, *kind, root.as_ref()).await?
                },
                (None, None) => continue,
            };
            if let Some(first) =
                claimed.insert(route.to_lowercase(), source.relative.clone())
            {
                return Err(RouteCollision {
                    route,
                    first,
                    second: source.relative.clone(),
                }
                .into());
            }
            routes.insert(source.relative.clone(), route);
        }
        Ok(Self { routes, pinned })
    }

    /// The route of a model page, by its naming IRI or else its path.
    async fn model(
        source: &RdfSource,
        kind: ModelKind,
        root: Option<&NamedNode>,
    ) -> Result<String> {
        let named = match (kind, root) {
            (ModelKind::Ontology, Some(root)) => Some((ONTOLOGIES, root)),
            (ModelKind::Taxonomy, Some(root)) => Some((TAXONOMIES, root)),
            (ModelKind::Shapes, Some(root))
                if Self::is_ontology(source, root).await? =>
            {
                Some((ONTOLOGIES, root))
            },
            _ => None,
        };
        Ok(match named {
            Some((index, root)) => {
                format!("{index}{}/", IriSlug::new(root.as_str()).as_str())
            },
            None => {
                format!(
                    "{}{}",
                    kind.route(),
                    SourcePath::new(&source.relative)?.as_str()
                )
            },
        })
    }

    async fn is_ontology(source: &RdfSource, root: &NamedNode) -> Result<bool> {
        let mut rows = source
            .view
            .dataset()
            .select(format!(
                "SELECT ?s WHERE {{ {} }} LIMIT 1",
                source
                    .view
                    .pattern(&format!("{root} a <{OWL_ONTOLOGY}>"), 0)
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }

    /// The route of the file at `relative`, if it is a model file or has a
    /// permalink.
    pub(super) fn route(&self, relative: &str) -> Option<&str> {
        self.routes.get(relative).map(String::as_str)
    }

    /// The route the overlay pins for the file at `relative`.
    pub(super) fn pinned_route(&self, relative: &str) -> Option<&str> {
        self.pinned
            .contains(relative)
            .then(|| self.route(relative))
            .flatten()
    }

    /// Whether the overlay pins the route of the file at `relative`.
    pub(super) fn pinned(&self, relative: &str) -> bool {
        self.pinned.contains(relative)
    }
}
