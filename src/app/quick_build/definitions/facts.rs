//! The Specs chapter facts of the placed specification builds: one
//! `ga:PublishedSpecification` per specification, or per top-level page of
//! a paginated family edition, each with its current-commit edition.
use {
    super::{placement::PlacedBuild, revision::EditionLabel},
    anyhow::Result,
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        namespace::{RDF_TYPE, term},
        specs::{EditionRoute, Specifications},
        stable_route::SPECIFICATIONS,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
};

const PROCESSOR: &str = "urn:grapharch:published-specifications";
const DCT_TITLE: &str = "http://purl.org/dc/terms/title";
/// The title of an edition built from the current commit.
const CURRENT_EDITION: &str = "Current edition";

/// The published specifications of one website.
pub(in crate::app::quick_build) struct SpecificationFacts {
    project: NamedNode,
    // bounded: a few statements per listed specification.
    quads:   Vec<Quad>,
}

impl SpecificationFacts {
    pub(in crate::app::quick_build) fn of(
        project: &NamedNode,
        builds: &[PlacedBuild],
    ) -> Result<Self> {
        let mut quads = Vec::new();
        // A target kept in its declared place beneath the site is one the
        // site publishes, so links to it by IRI resolve.
        for placed in builds {
            for target in placed.targets.iter().filter(|target| target.kept) {
                quads.push(Quad::new(
                    project.clone(),
                    term("target"),
                    target.target.iri.clone(),
                    GraphName::DefaultGraph,
                ));
                quads.push(Quad::new(
                    identity("quick-target", &[project.as_str()]),
                    term("containsTarget"),
                    target.target.iri.clone(),
                    GraphName::DefaultGraph,
                ));
            }
        }
        let mut done: Vec<&str> = Vec::new(); // bounded: the placed builds.
        for (order, placed) in builds.iter().enumerate() {
            if done.contains(&placed.slug.as_str()) {
                continue;
            }
            done.push(&placed.slug);
            let versions: Vec<&PlacedBuild> = builds
                .iter()
                .filter(|other| other.slug == placed.slug)
                .collect(); // bounded: as above.
            let (Some(edition), Some(outline)) =
                (placed.edition(), &placed.outline)
            else {
                continue
            };
            let chapters: Vec<_> = outline
                .pages
                .iter()
                .filter(|page| page.ontology.is_some())
                .collect(); // bounded: the edition's pages.
            if versions.len() == 1 && chapters.len() > 1 {
                for (index, page) in chapters.into_iter().enumerate() {
                    let slug = format!(
                        "{}-{}",
                        placed.slug,
                        page.folder.trim_end_matches('/')
                    );
                    let route = EditionRoute::try_new(&format!(
                        "{}{}",
                        edition.route.as_str(),
                        page.folder
                    ))?;
                    let subject = page.ontology.as_ref();
                    Self::specification(
                        &mut quads,
                        (placed.project(), &slug),
                        &page.title,
                        (order * 1000 + index) as u32,
                        subject,
                        &[(
                            EditionLabel {
                                title: CURRENT_EDITION.to_owned(),
                                ..EditionLabel::default()
                            },
                            route,
                            Vec::new(),
                        )],
                    );
                }
                continue;
            }
            let editions: Vec<_> = versions
                .iter()
                .filter_map(|version| {
                    let label = version.build.version.as_ref().map_or_else(
                        || {
                            EditionLabel {
                                title: CURRENT_EDITION.to_owned(),
                                ..EditionLabel::default()
                            }
                        },
                        |declared| declared.label.clone(),
                    );
                    // The website's own addresses of the version.
                    let aliases = version
                        .build
                        .version
                        .iter()
                        .flat_map(|declared| &declared.aliases)
                        .filter_map(|alias| Some(alias.website()?.to_owned()))
                        .collect(); // bounded: a version's aliases.
                    Some((label, version.edition()?.route.clone(), aliases))
                })
                .collect(); // bounded: the placed builds.
            Self::specification(
                &mut quads,
                (placed.project(), &placed.slug),
                &outline.title,
                order as u32,
                outline.ontology.as_ref(),
                &editions,
            );
        }
        Ok(Self { project: project.clone(), quads })
    }

    fn specification(
        quads: &mut Vec<Quad>,
        (owner, slug): (&NamedNode, &str),
        title: &str,
        order: u32,
        subject: Option<&NamedNode>,
        editions: &[(EditionLabel, EditionRoute, Vec<String>)],
    ) {
        let specification =
            identity("published-specification", &[owner.as_str(), slug]);
        let mut statements: Vec<(NamedNode, NamedNode, Term)> = vec![
            // bounded: four statements and eight per edition.
            (
                specification.clone(),
                NamedNode::new_unchecked(RDF_TYPE),
                term("PublishedSpecification").into(),
            ),
            (
                specification.clone(),
                term("slug"),
                Literal::new_simple_literal(slug).into(),
            ),
            (
                specification.clone(),
                NamedNode::new_unchecked(DCT_TITLE),
                Literal::new_simple_literal(title).into(),
            ),
            (
                specification.clone(),
                term("order"),
                Literal::from(order).into(),
            ),
        ];
        for (label, route, aliases) in editions {
            let edition = identity("specification-edition", &[
                owner.as_str(),
                slug,
                route.as_str(),
            ]);
            statements.extend([
                (
                    specification.clone(),
                    term("specificationEdition"),
                    edition.clone().into(),
                ),
                (
                    edition.clone(),
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("SpecificationEdition").into(),
                ),
                (
                    edition.clone(),
                    NamedNode::new_unchecked(DCT_TITLE),
                    Literal::new_simple_literal(&label.title).into(),
                ),
                (
                    edition.clone(),
                    term("editionRoute"),
                    Literal::new_simple_literal(route.as_str()).into(),
                ),
            ]);
            statements.extend(aliases.iter().map(|alias| {
                (
                    edition.clone(),
                    term("routeAlias"),
                    Literal::new_simple_literal(alias).into(),
                )
            }));
            let optional = [
                label.description.as_ref().map(|value| {
                    (
                        NamedNode::new_unchecked(
                            "http://purl.org/dc/terms/description",
                        ),
                        value,
                    )
                }),
                label
                    .status
                    .as_ref()
                    .map(|value| (term("publicationStatus"), value)),
                label
                    .icon
                    .as_ref()
                    .map(|(name, _)| (term("iconName"), name)),
                label
                    .icon
                    .as_ref()
                    .map(|(_, tone)| (term("iconTone"), tone)),
            ];
            for (predicate, value) in optional.into_iter().flatten() {
                statements.push((
                    edition.clone(),
                    predicate,
                    Literal::new_simple_literal(value).into(),
                ));
            }
            if let Some(order) = label.order {
                statements.push((
                    edition.clone(),
                    term("order"),
                    Literal::from(order).into(),
                ));
            }
        }
        if let Some(subject) = subject {
            statements.push((
                specification,
                term("specifies"),
                subject.clone().into(),
            ));
        }
        quads.extend(
            statements
                .into_iter()
                .map(|(s, p, o)| Quad::new(s, p, o, GraphName::DefaultGraph)),
        );
    }

    pub(in crate::app::quick_build) fn is_empty(&self) -> bool {
        self.quads.is_empty()
    }

    /// The folder of the Specs chapter's landing page, if it has one: it
    /// lists several specifications or editions, so the tab does not open
    /// one directly.
    pub(super) fn landing(&self) -> Option<&'static str> {
        let class: Term = term("SpecificationEdition").into();
        let editions = self
            .quads
            .iter()
            .filter(|quad| {
                quad.predicate.as_str() == RDF_TYPE && quad.object == class
            })
            .count();
        let alias = term("routeAlias");
        let taken = self.quads.iter().any(|quad| {
            quad.predicate == alias &&
                matches!(&quad.object, Term::Literal(value) if value.value() == SPECIFICATIONS)
        });
        (editions > 1).then(|| Specifications::landing_beside(taken))
    }
}

#[async_trait]
impl Collector for SpecificationFacts {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    PROCESSOR,
            describes: Described::Project,
        })
    }

    fn role(&self) -> grapharch_core::SourceRole {
        grapharch_core::SourceRole::Definition
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let mut hash = Sha256::new();
        for quad in &self.quads {
            hash.update(quad.to_string().as_bytes());
            stream.write(quad.clone()).await?;
        }
        Ok(format!(
            "published-specifications-v1:{}",
            hex::encode(hash.finalize())
        ))
    }
}
