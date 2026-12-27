//! The specifications a website publishes, read from
//! `ga:PublishedSpecification` and `ga:SpecificationEdition` facts in the
//! pinned revision.
use {
    super::route::EditionRoute,
    crate::{
        namespace::term,
        site_issue::SiteIssue,
        stable_route::{SPECIFICATION_VERSIONS, SPECIFICATIONS},
        view::RevisionView,
    },
    anyhow::{Context, Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

const DCT: &str = "http://purl.org/dc/terms/";
/// Most specifications one website lists.
const MAX_SPECIFICATIONS: usize = 256;
/// Most editions one specification lists.
const MAX_EDITIONS: usize = 64;

/// One rendered edition of a specification: a version, a branch or the
/// current commit.
#[derive(Clone, Debug)]
pub struct Edition {
    pub(crate) id:    NamedNode,
    pub title:        String,
    pub description:  Option<String>,
    pub status:       Option<String>,
    pub icon:         Option<(String, String)>,
    pub route:        EditionRoute,
    pub(crate) order: Option<u32>,
}

/// The distinct named classes and properties reported in an ontology overview.
#[derive(Clone, Copy, Debug)]
pub struct OntologyCounts {
    pub classes:    u64,
    pub properties: u64,
}

impl OntologyCounts {
    pub fn label(self) -> String {
        format!(
            "{} {}, {} {}",
            self.classes,
            if self.classes == 1 {
                "class"
            } else {
                "classes"
            },
            self.properties,
            if self.properties == 1 {
                "property"
            } else {
                "properties"
            },
        )
    }

    async fn read(
        view: &RevisionView,
        ontology: &NamedNode,
    ) -> Result<Option<Self>> {
        match (
            view.optional(ontology, "ontologyClassCount").await?,
            view.optional(ontology, "ontologyPropertyCount").await?,
        ) {
            (None, None) => Ok(None),
            (Some(Term::Literal(classes)), Some(Term::Literal(properties))) => {
                Ok(Some(Self {
                    classes:    classes.value().parse()?,
                    properties: properties.value().parse()?,
                }))
            },
            _ => bail!("incomplete or invalid ontology counts for {ontology}"),
        }
    }
}

/// One specification, with its editions in display order.
#[derive(Clone, Debug)]
pub struct Specification {
    pub(crate) id:    NamedNode,
    pub slug:         String,
    pub title:        String,
    pub description:  Option<String>,
    pub(crate) order: Option<u32>,
    pub counts:       Option<OntologyCounts>,
    generated:        bool,
    /// The subject the specification documents, such as an `owl:Ontology`,
    /// whose Data page the card links.
    pub subject:      Option<NamedNode>,
    // bounded: MAX_EDITIONS.
    pub editions:     Vec<Edition>,
}

impl Specification {
    /// Whether the build generated this specification beneath its subject's
    /// Data page, rather than from publication definitions.
    fn generated(&self) -> bool { self.generated }
}

/// Every published specification of a website, in display order.
#[derive(Debug)]
pub struct Specifications(
    // bounded: MAX_SPECIFICATIONS.
    Vec<Specification>,
    /// Specifications skipped because an earlier one has their slug.
    // bounded: MAX_SPECIFICATIONS.
    Vec<SiteIssue>,
    /// The folder of the landing page.
    &'static str,
);

impl Specifications {
    pub async fn read(view: &RevisionView) -> Result<Self> {
        let mut specifications: BTreeMap<NamedNode, Specification> =
            BTreeMap::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?s ?slug ?title ?description ?order ?subject \
                 ?generated WHERE {{ {} {} {} OPTIONAL {{ {} }} OPTIONAL {{ \
                 {} }} OPTIONAL {{ {} }} OPTIONAL {{ {} }} }} ORDER BY ?s",
                view.pattern(
                    &format!("?s a {}", term("PublishedSpecification")),
                    0
                ),
                view.pattern(&format!("?s {} ?slug", term("slug")), 1),
                view.pattern(&format!("?s <{DCT}title> ?title"), 2),
                view.pattern(&format!("?s <{DCT}description> ?description"), 3),
                view.pattern(&format!("?s {} ?order", term("order")), 4),
                view.pattern(&format!("?s {} ?subject", term("specifies")), 5),
                view.pattern(
                    &format!(
                        "?s {} ?generated",
                        term("generatedSpecification")
                    ),
                    6
                ),
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let id = named(&row["s"])?;
            ensure!(
                !specifications.contains_key(&id),
                "published specification {id} declares more than one slug, \
                 title, description, order or subject"
            );
            ensure!(
                specifications.len() < MAX_SPECIFICATIONS,
                "a website lists at most {MAX_SPECIFICATIONS} specifications"
            );
            let slug = text(&row["slug"])?;
            ensure!(
                EditionRoute::segment(&slug),
                "published specification {id} has an invalid slug {slug:?}"
            );
            specifications.insert(id.clone(), Specification {
                slug,
                title: text(&row["title"])?,
                description: row.get("description").map(text).transpose()?,
                order: row.get("order").map(order).transpose()?,
                subject: row.get("subject").map(named).transpose()?,
                editions: Vec::new(),
                counts: None,
                generated: matches!(row.get("generated"), Some(Term::Literal(value)) if value.value() == "true"),
                id,
            });
        }
        Self::editions(view, &mut specifications).await?;
        let mut list: Vec<Specification> =
            specifications.into_values().collect(); // bounded: MAX_SPECIFICATIONS.
        for specification in &mut list {
            if let Some(subject) = &specification.subject {
                specification.counts =
                    OntologyCounts::read(view, subject).await?;
                if let Some(Term::Literal(description)) =
                    view.optional(subject, "ontologySummary").await?
                {
                    specification.description =
                        Some(description.value().to_owned());
                }
            }
            ensure!(
                !specification.editions.is_empty(),
                "published specification {} has no ga:SpecificationEdition",
                specification.id
            );
            specification.editions.sort_by(|a, b| {
                (a.order.unwrap_or(u32::MAX), &a.title)
                    .cmp(&(b.order.unwrap_or(u32::MAX), &b.title))
            });
        }
        list.sort_by(|a, b| {
            (a.order.unwrap_or(u32::MAX), &a.title, &a.id).cmp(&(
                b.order.unwrap_or(u32::MAX),
                &b.title,
                &b.id,
            ))
        });
        // A specification its publication definitions declare supersedes
        // the one a build generates beneath the same subject's Data page.
        let declared: Vec<NamedNode> = list
            .iter()
            .filter(|specification| !specification.generated())
            .filter_map(|specification| specification.subject.clone())
            .collect(); // bounded: MAX_SPECIFICATIONS.
        list.retain(|specification| {
            !specification.generated() ||
                specification
                    .subject
                    .as_ref()
                    .is_none_or(|subject| !declared.contains(subject))
        });
        // The first specification in display order keeps a shared slug and
        // its route; a later one is skipped.
        let mut slugs = BTreeMap::new(); // bounded: MAX_SPECIFICATIONS.
        let mut issues = Vec::new(); // bounded: MAX_SPECIFICATIONS.
        list.retain(|specification| {
            match slugs.get(&specification.slug) {
                Some(kept) => {
                    issues.push(SiteIssue::DuplicateSpecificationRoute {
                        slug:    specification.slug.clone(),
                        kept:    NamedNode::clone(kept),
                        dropped: specification.id.clone(),
                    });
                    false
                },
                None => {
                    slugs.insert(
                        specification.slug.clone(),
                        specification.id.clone(),
                    );
                    true
                },
            }
        });
        let taken = view
            .dataset()
            .select(format!(
                "SELECT ?e WHERE {{ {} {} }} LIMIT 1",
                view.pattern(
                    &format!("?e a {}", term("SpecificationEdition")),
                    0
                ),
                view.pattern(
                    &format!("?e {} \"{SPECIFICATIONS}\"", term("routeAlias")),
                    1
                ),
            ))
            .await?
            .next()
            .await?
            .is_some();
        Ok(Self(list, issues, Self::landing_beside(taken)))
    }

    /// The folder of the Specs landing page: [`SPECIFICATIONS`], unless it
    /// is `taken` as the address of a version.
    pub fn landing_beside(taken: bool) -> &'static str {
        if taken {
            SPECIFICATION_VERSIONS
        } else {
            SPECIFICATIONS
        }
    }

    /// The folder of the Specs landing page.
    pub fn landing(&self) -> &'static str { self.2 }

    async fn editions(
        view: &RevisionView,
        specifications: &mut BTreeMap<NamedNode, Specification>,
    ) -> Result<()> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?s ?e ?title ?route ?description ?status ?icon ?tone \
                 ?order WHERE {{ {} {} {} {} OPTIONAL {{ {} }} OPTIONAL {{ {} \
                 }} OPTIONAL {{ {} }} OPTIONAL {{ {} }} OPTIONAL {{ {} }} }} \
                 ORDER BY ?s ?e",
                view.pattern(
                    &format!("?s {} ?e", term("specificationEdition")),
                    0
                ),
                view.pattern(
                    &format!("?e a {}", term("SpecificationEdition")),
                    1
                ),
                view.pattern(&format!("?e <{DCT}title> ?title"), 2),
                view.pattern(&format!("?e {} ?route", term("editionRoute")), 3),
                view.pattern(&format!("?e <{DCT}description> ?description"), 4),
                view.pattern(
                    &format!("?e {} ?status", term("publicationStatus")),
                    5
                ),
                view.pattern(&format!("?e {} ?icon", term("iconName")), 6),
                view.pattern(&format!("?e {} ?tone", term("iconTone")), 7),
                view.pattern(&format!("?e {} ?order", term("order")), 8),
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let owner = named(&row["s"])?;
            let id = named(&row["e"])?;
            let specification =
                specifications.get_mut(&owner).ok_or_else(|| {
                    anyhow::anyhow!(
                        "specification edition {id} belongs to {owner}, which \
                         is not a ga:PublishedSpecification with a slug and \
                         title"
                    )
                })?;
            ensure!(
                !specification
                    .editions
                    .iter()
                    .any(|edition| edition.id == id),
                "specification edition {id} declares more than one title, \
                 route, description, status, icon or order"
            );
            ensure!(
                specification.editions.len() < MAX_EDITIONS,
                "specification {owner} lists more than {MAX_EDITIONS} editions"
            );
            let icon = match (row.get("icon"), row.get("tone")) {
                (None, None) => None,
                (Some(icon), Some(tone)) => Some((text(icon)?, text(tone)?)),
                _ => {
                    bail!(
                        "specification edition {id} declares ga:iconName and \
                         ga:iconTone together"
                    )
                },
            };
            specification.editions.push(Edition {
                title: text(&row["title"])?,
                route: EditionRoute::try_new(&text(&row["route"])?)
                    .with_context(|| format!("specification edition {id}"))?,
                description: row.get("description").map(text).transpose()?,
                status: row.get("status").map(text).transpose()?,
                order: row.get("order").map(order).transpose()?,
                icon,
                id,
            });
        }
        Ok(())
    }

    /// The primary edition declared for this ontology.
    pub fn ontology_route(&self, ontology: &NamedNode) -> Option<&str> {
        self.0
            .iter()
            .find(|specification| {
                !specification.generated() &&
                    specification.subject.as_ref() == Some(ontology)
            })
            .map(|specification| {
                specification.editions[0]
                    .route
                    .as_str()
                    .trim_end_matches('/')
            })
    }

    /// The folders beneath `spec/` of the specifications that publication
    /// definitions declare.
    pub fn declared_folders(&self) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(|specification| !specification.generated())
            .flat_map(|specification| &specification.editions)
            .filter_map(|edition| {
                edition
                    .route
                    .as_str()
                    .strip_prefix(SPECIFICATIONS)?
                    .split('/')
                    .next()
            })
            .filter(|folder| !folder.is_empty())
    }

    pub fn ontology_family(&self) -> bool {
        self.0.len() > 1 &&
            self.0.iter().all(|specification| {
                specification.counts.is_some() &&
                    specification.editions.len() == 1
            })
    }

    pub fn as_slice(&self) -> &[Specification] { &self.0 }

    pub fn is_empty(&self) -> bool { self.0.is_empty() }

    /// The specifications skipped for a shared slug.
    pub fn issues(&self) -> &[SiteIssue] { &self.1 }
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("specification facts must name IRIs, not {other}"),
    }
}

fn text(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal)
            if !literal.value().trim().is_empty() &&
                !literal.value().contains(['\n', '\r']) =>
        {
            Ok(literal.value().to_owned())
        },
        other => {
            bail!("specification text must be a nonempty line, not {other}")
        },
    }
}

fn order(term: &Term) -> Result<u32> {
    crate::validation::unsigned(term, "specification order")
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
