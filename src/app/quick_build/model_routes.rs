//! The route of each RDF file page, by the stable route scheme of
//! [`grapharch_core::stable_route`]: a `ga:permalink` the overlay gives
//! the file; else, for an ontology or concept scheme, its readable slug
//! beneath `data/ontologies/` or `data/taxonomies/`, whatever kind of model the
//! file's content makes it; else the file's whole path beneath its Data
//! section. When two files would share one route, or declare one slug,
//! the later one is told apart and the collision is a quality issue.
use {
    super::{
        generated_names::GeneratedNames,
        permalinks::Permalinks,
        rdf_models::ModelKind,
        rdf_sources::RdfSource,
    },
    anyhow::{Result, bail},
    grapharch_core::{
        pdf_name::Slug,
        site_issue::SiteIssue,
        stable_route::{
            IriSlug,
            ONTOLOGIES,
            OntologySlug,
            SourcePath,
            TAXONOMIES,
        },
    },
    grapharch_known_vocabularies::Registry,
    oxrdf::{NamedNode, Term},
    std::collections::{BTreeMap, BTreeSet},
};

/// Most numbered alternatives tried for one taken route.
const MAX_ALTERNATIVES: usize = 1024;
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const PREFERRED_PREFIX: &str =
    "http://purl.org/vocab/vann/preferredNamespacePrefix";

/// An ontology or concept scheme page whose slug was told apart from
/// another's with a hash, reported as an informational issue.
#[derive(Clone, Debug)]
pub(super) struct QualifiedSlug {
    pub(super) root:  NamedNode,
    pub(super) plain: String,
    pub(super) slug:  String,
    /// The page kept its name; a declared specification has the name of
    /// the one generated from this ontology.
    declared:         bool,
}

impl QualifiedSlug {
    /// The stable diagnostic code.
    pub(super) const CODE: &'static str = "qualified-ontology-slug";

    pub(super) fn message(&self) -> String {
        if self.declared {
            return format!(
                "a declared specification is published as `{}`, so the one \
                 generated from <{}> is published as `{}`; declare a ga:slug \
                 for the ontology to choose another",
                self.plain,
                self.root.as_str(),
                self.slug
            );
        }
        format!(
            "another ontology or concept scheme also reads `{}`, so <{}> is \
             published as `{}`; declare a ga:slug or \
             vann:preferredNamespacePrefix to choose another",
            self.plain,
            self.root.as_str(),
            self.slug
        )
    }
}

/// A model page routed by the slug of its naming IRI.
struct Named {
    relative: String,
    index:    &'static str,
    root:     NamedNode,
    slug:     OntologySlug,
    declared: bool,
    /// The overlay pins the page's route; the slug still names its
    /// specification and PDF.
    pinned:   bool,
}

/// The routes of the RDF file pages that are not the home page.
#[derive(Default)]
pub(super) struct ModelRoutes {
    // bounded: one per collected RDF file.
    routes:    BTreeMap<String, String>,
    // bounded: the overlay's permalinks.
    pinned:    BTreeSet<String>,
    // bounded: one per collected model file.
    qualified: BTreeMap<String, QualifiedSlug>,
    // bounded: one per collected model file.
    resolvers: BTreeMap<String, String>,
    // bounded: at most three per collected RDF file.
    issues:    Vec<SiteIssue>,
    // bounded: one per collected model file.
    slugs:     BTreeMap<String, OntologySlug>,
}

impl ModelRoutes {
    /// The route of every model file and of every permalinked file.
    pub(super) async fn read(
        sources: &[RdfSource],
        mut permalinks: Permalinks,
        names: &GeneratedNames<'_>,
    ) -> Result<Self> {
        let mut routes = BTreeMap::new();
        let mut pinned = BTreeSet::new();
        // bounded: one per collected model file.
        let mut named: Vec<Named> = Vec::new();
        let registry = Registry::shipped().await?;
        for source in sources {
            let permalink = permalinks.get(&source.relative);
            if let Some(route) = permalink {
                pinned.insert(source.relative.clone());
                routes.insert(source.relative.clone(), route.to_owned());
            }
            if let Some((kind, root)) = &source.model {
                match Self::naming(source, *kind, root.as_ref()).await? {
                    Some((index, root)) => {
                        let (slug, declared) =
                            Self::slug(source, &root, &permalinks, &registry)
                                .await?;
                        named.push(Named {
                            relative: source.relative.clone(),
                            index,
                            root,
                            slug,
                            declared,
                            pinned: permalink.is_some(),
                        });
                    },
                    None if permalink.is_some() => {},
                    None => {
                        routes.insert(
                            source.relative.clone(),
                            format!(
                                "{}{}",
                                kind.route(),
                                SourcePath::new(&source.relative)?.as_str()
                            ),
                        );
                    },
                }
            }
        }
        let mut issues = permalinks.take_issues();
        let mut qualified = Self::resolve(&mut named)?;
        let mut resolvers = BTreeMap::new();
        // Each resolver route without case. One IRI may name pages of
        // several files, and two IRIs may differ only in scheme, trailing
        // separator or case; the resolver leads to the first in order.
        let mut resolved: BTreeSet<String> = BTreeSet::new();
        for page in &named {
            let route = IriSlug::new(page.root.as_str()).route();
            if resolved.insert(route.to_lowercase()) {
                resolvers.insert(page.relative.clone(), route);
            }
        }
        // The slugs of all pages, without case.
        let mut taken: BTreeSet<String> = named
            .iter()
            .map(|page| page.slug.as_str().to_ascii_lowercase())
            .collect();
        let mut slugs = BTreeMap::new();
        for mut page in named {
            if !page.pinned {
                routes.insert(
                    page.relative.clone(),
                    format!("{}{}/", page.index, page.slug.as_str()),
                );
            }
            // The page keeps its route; only its specification and PDF
            // take another name.
            if names.gives_way(&page.relative, &page.slug) {
                let slug = Self::free(&page, |slug| {
                    names.is_declared(slug) ||
                        taken.contains(&slug.as_str().to_ascii_lowercase())
                });
                taken.insert(slug.as_str().to_ascii_lowercase());
                qualified.insert(page.relative.clone(), QualifiedSlug {
                    root:     page.root.clone(),
                    plain:    page.slug.as_str().to_owned(),
                    slug:     slug.as_str().to_owned(),
                    declared: true,
                });
                page.slug = slug;
            }
            slugs.insert(page.relative, page.slug);
        }
        // Each route without case, with the file claiming it; a later file
        // whose route is taken is published at the first free numbered
        // route beside it.
        let mut claimed: BTreeMap<String, String> = BTreeMap::new();
        for (relative, route) in &mut routes {
            let Some(first) = claimed.get(&route.to_lowercase()).cloned()
            else {
                claimed.insert(route.to_lowercase(), relative.clone());
                continue;
            };
            let fallback = Self::free_route(&claimed, route)?;
            issues.push(SiteIssue::CollidingDataRoute {
                route: route.clone(),
                first,
                second: relative.clone(),
                fallback: fallback.clone(),
            });
            claimed.insert(fallback.to_lowercase(), relative.clone());
            *route = fallback;
        }
        Ok(Self {
            routes,
            pinned,
            qualified,
            resolvers,
            issues,
            slugs,
        })
    }

    /// The first of `route` numbered `-2`, `-3`, … that no file claims.
    fn free_route(
        claimed: &BTreeMap<String, String>,
        route: &str,
    ) -> Result<String> {
        let (stem, slash) = match route.strip_suffix('/') {
            Some(stem) => (stem, "/"),
            None => (route, ""),
        };
        for number in 2..=MAX_ALTERNATIVES {
            let candidate = format!("{stem}-{number}{slash}");
            if !claimed.contains_key(&candidate.to_lowercase()) {
                return Ok(candidate);
            }
        }
        bail!("no free Data route beside {route}")
    }

    /// Tell apart pages whose slugs collide without case, across Data
    /// sections, since a slug also names a specification and a PDF: a
    /// declared slug keeps it, else the first naming IRI in order; the
    /// others take a hash, qualified further while that is taken.
    fn resolve(named: &mut [Named]) -> Result<BTreeMap<String, QualifiedSlug>> {
        named.sort_by(|a, b| {
            b.declared
                .cmp(&a.declared)
                .then_with(|| a.root.cmp(&b.root))
                .then_with(|| a.relative.cmp(&b.relative))
        });
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let mut qualified = BTreeMap::new();
        for page in named.iter_mut() {
            if taken.insert(page.slug.as_str().to_ascii_lowercase()) {
                continue;
            }
            let slug = Self::free(page, |slug| {
                taken.contains(&slug.as_str().to_ascii_lowercase())
            });
            taken.insert(slug.as_str().to_ascii_lowercase());
            qualified.insert(page.relative.clone(), QualifiedSlug {
                root:     page.root.clone(),
                plain:    page.slug.as_str().to_owned(),
                slug:     slug.as_str().to_owned(),
                declared: false,
            });
            page.slug = slug;
        }
        Ok(qualified)
    }

    /// The first slug not yet taken among: the slug qualified by a hash of
    /// the naming IRI, by a hash of the IRI and the file's path (one IRI
    /// may name pages of several files), then by that hash and a counter.
    fn free(
        page: &Named,
        taken: impl Fn(&OntologySlug) -> bool,
    ) -> OntologySlug {
        let by_file = format!("{}\n{}", page.root.as_str(), page.relative);
        let candidates = [page.root.as_str().to_owned(), by_file.clone()]
            .into_iter()
            .chain((2u32..).map(|counter| format!("{by_file}\n{counter}")));
        candidates
            .map(|key| {
                page.slug
                    .qualified(&key)
                    .expect("a qualified slug is a valid slug")
            })
            .find(|slug| !taken(slug))
            .expect("some counter yields a free slug")
    }

    /// The Data section and naming IRI of a page routed by a slug: an
    /// ontology, whatever kind of model its file is, or a concept scheme.
    async fn naming(
        source: &RdfSource,
        kind: ModelKind,
        root: Option<&NamedNode>,
    ) -> Result<Option<(&'static str, NamedNode)>> {
        Ok(match (kind, root) {
            (ModelKind::Ontology, Some(root)) => {
                Some((ONTOLOGIES, root.clone()))
            },
            (ModelKind::Taxonomy, Some(root)) => {
                Some((TAXONOMIES, root.clone()))
            },
            (ModelKind::Shapes, Some(root))
                if Self::is_ontology(source, root).await? =>
            {
                Some((ONTOLOGIES, root.clone()))
            },
            _ => None,
        })
    }

    /// The slug of `root` and whether the overlay declares it: the
    /// overlay's `ga:slug`, else its preferred namespace prefix, else the
    /// prefix the shipped known-vocabulary registry gives it, else the
    /// readable IRI path, else the IRI's host.
    async fn slug(
        source: &RdfSource,
        root: &NamedNode,
        permalinks: &Permalinks,
        registry: &Registry,
    ) -> Result<(OntologySlug, bool)> {
        if let Some(slug) = permalinks.slug(root) {
            return Ok((OntologySlug::new(slug.clone()), true));
        }
        // Of several prefixes, the first usable one in order.
        let mut preferred: Option<Slug> = None;
        let mut prefixes = source
            .view
            .objects_by(root, &NamedNode::new(PREFERRED_PREFIX)?)
            .await?;
        while let Some(row) = prefixes.next().await? {
            if let Term::Literal(prefix) = &row["value"] &&
                let Ok(slug) = Slug::from_text(prefix.value()) &&
                preferred
                    .as_ref()
                    .is_none_or(|first| slug.as_str() < first.as_str())
            {
                preferred = Some(slug);
            }
        }
        if let Some(slug) = preferred {
            return Ok((OntologySlug::new(slug), false));
        }
        if let Some(known) = registry.by_ontology(root) &&
            let Ok(slug) = Slug::from_text(&known.prefix)
        {
            return Ok((OntologySlug::new(slug), false));
        }
        if let Some(slug) = OntologySlug::readable(root.as_str()) {
            return Ok((slug, false));
        }
        let host = root
            .as_str()
            .split_once("://")
            .map_or(root.as_str(), |(_, rest)| rest)
            .split('/')
            .next()
            .unwrap_or_default()
            .trim_start_matches("www.");
        Ok((OntologySlug::new(Slug::from_text(host)?), false))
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

    /// The slug of the page of the file at `relative`, or of its
    /// specification, when it was told apart from another's.
    pub(super) fn qualified(&self, relative: &str) -> Option<&QualifiedSlug> {
        self.qualified.get(relative)
    }

    /// The IRI resolver route that redirects to the page of the file at
    /// `relative`, when an ontology or concept scheme names the page.
    pub(super) fn resolver(&self, relative: &str) -> Option<&str> {
        self.resolvers.get(relative).map(String::as_str)
    }

    /// The slug that names the specification and PDF of the ontology or
    /// concept scheme of the file at `relative`.
    pub(super) fn ontology_slug(
        &self,
        relative: &str,
    ) -> Option<&OntologySlug> {
        self.slugs.get(relative)
    }

    /// Whether the overlay pins the route of the file at `relative`.
    pub(super) fn pinned(&self, relative: &str) -> bool {
        self.pinned.contains(relative)
    }

    /// The route and slug collisions resolved by telling a page apart.
    pub(super) fn issues(&self) -> &[SiteIssue] { &self.issues }
}
