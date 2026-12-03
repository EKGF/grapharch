//! Sections and subsections declared in the pinned revision.
use {
    super::{SectionIri, SectionRoute, SubsectionIri},
    crate::publication::{term, view::RevisionView},
    anyhow::{Context, Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";
/// Most sections a website may declare.
const MAX_SECTIONS: usize = 16;
/// Most subsections a website may declare.
const MAX_SUBSECTIONS: usize = 128;

/// One primary website section.
#[derive(Clone, Debug)]
pub(crate) struct Section {
    pub(crate) iri:         SectionIri,
    pub(crate) label:       String,
    pub(crate) description: Option<String>,
    pub(crate) route:       SectionRoute,
}

/// One kind of content within a section.
#[derive(Clone, Debug)]
pub(crate) struct Subsection {
    pub(crate) iri:         SubsectionIri,
    pub(crate) label:       String,
    pub(crate) description: Option<String>,
    pub(crate) section:     SectionIri,
    /// Only pages of this class are listed and counted, when given.
    pub(crate) page_class:  Option<NamedNode>,
}

/// Every declared section and subsection, each list in display order; empty
/// until read.
#[derive(Clone, Debug, Default)]
pub(crate) struct SectionCatalogue {
    // bounded: MAX_SECTIONS and MAX_SUBSECTIONS declarations.
    sections:    Vec<Section>,
    subsections: Vec<Subsection>,
}

impl SectionCatalogue {
    pub(crate) async fn read(view: &RevisionView) -> Result<Self> {
        let mut sections: Vec<Section> = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s ?label ?order ?route ?description WHERE \
                 {{ {} {} {} {} OPTIONAL {{ {} }} }} ORDER BY ?order ?s",
                view.pattern(&format!("?s a {}", term("SiteSection")), 0),
                view.pattern(&format!("?s <{RDFS_LABEL}> ?label"), 1),
                view.pattern(&format!("?s {} ?order", term("sectionOrder")), 2),
                view.pattern(&format!("?s {} ?route", term("sectionRoute")), 3),
                view.pattern(
                    &format!("?s <{DCT_DESCRIPTION}> ?description"),
                    4
                ),
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let iri = SectionIri::new(named(&row["s"])?);
            ensure!(
                !sections.iter().any(|section| section.iri == iri),
                "website section {iri} declares more than one label, order, \
                 route or description"
            );
            ensure!(
                sections.len() < MAX_SECTIONS,
                "website declares more than {MAX_SECTIONS} sections"
            );
            // The query orders by it; it must be a number to do so.
            integer(&row["order"])?;
            sections.push(Section {
                label: text(&row["label"])?,
                description: row.get("description").map(text).transpose()?,
                route: SectionRoute::try_new(&route(&row["route"])?)
                    .with_context(|| format!("website section {iri}"))?,
                iri,
            });
        }
        for required in [SectionIri::documentation(), SectionIri::repository()]
        {
            ensure!(
                sections.iter().any(|section| section.iri == required),
                "the website section catalogue lacks {required}"
            );
        }
        let subsections = Self::subsections(view, &sections).await?;
        Ok(Self { sections, subsections })
    }

    async fn subsections(
        view: &RevisionView,
        sections: &[Section],
    ) -> Result<Vec<Subsection>> {
        let mut subsections: Vec<Subsection> = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s ?label ?order ?section ?class \
                 ?description WHERE {{ {} {} {} {} OPTIONAL {{ {} }} OPTIONAL \
                 {{ {} }} }} ORDER BY ?order ?s",
                view.pattern(&format!("?s a {}", term("SiteSubsection")), 0),
                view.pattern(&format!("?s <{RDFS_LABEL}> ?label"), 1),
                view.pattern(&format!("?s {} ?order", term("sectionOrder")), 2),
                view.pattern(
                    &format!("?s {} ?section", term("subsectionOf")),
                    3
                ),
                view.pattern(
                    &format!("?s {} ?class", term("subsectionPageClass")),
                    4
                ),
                view.pattern(
                    &format!("?s <{DCT_DESCRIPTION}> ?description"),
                    5
                ),
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let iri = SubsectionIri::new(named(&row["s"])?);
            ensure!(
                !subsections.iter().any(|subsection| subsection.iri == iri),
                "website subsection {iri} declares more than one label, \
                 order, section, page class or description"
            );
            ensure!(
                subsections.len() < MAX_SUBSECTIONS,
                "website declares more than {MAX_SUBSECTIONS} subsections"
            );
            let section = SectionIri::new(named(&row["section"])?);
            ensure!(
                sections.iter().any(|candidate| candidate.iri == section),
                "website subsection {iri} belongs to undeclared section \
                 {section}"
            );
            integer(&row["order"])?;
            subsections.push(Subsection {
                label: text(&row["label"])?,
                description: row.get("description").map(text).transpose()?,
                page_class: row.get("class").map(named).transpose()?,
                section,
                iri,
            });
        }
        Ok(subsections)
    }

    /// Sections in header tab order.
    pub(crate) fn sections(&self) -> &[Section] { &self.sections }

    pub(crate) fn section(&self, iri: &SectionIri) -> Option<&Section> {
        self.sections.iter().find(|section| &section.iri == iri)
    }

    pub(crate) fn subsection(
        &self,
        iri: &SubsectionIri,
    ) -> Option<&Subsection> {
        self.subsections
            .iter()
            .find(|subsection| &subsection.iri == iri)
    }

    /// The subsections of one section, in sidebar order.
    pub(crate) fn subsections_of<'a>(
        &'a self,
        section: &'a SectionIri,
    ) -> impl Iterator<Item = &'a Subsection> {
        self.subsections
            .iter()
            .filter(move |subsection| &subsection.section == section)
    }
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("website section facts must name IRIs, not {other}"),
    }
}

fn text(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal) if !literal.value().trim().is_empty() => {
            Ok(literal.value().to_owned())
        },
        other => bail!("website section text must be nonempty, not {other}"),
    }
}

fn route(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal) => Ok(literal.value().to_owned()),
        other => bail!("ga:sectionRoute must be a literal, not {other}"),
    }
}

fn integer(term: &Term) -> Result<i64> {
    match term {
        Term::Literal(literal) => {
            literal.value().parse().with_context(|| {
                format!("ga:sectionOrder must be an integer, not {literal}")
            })
        },
        other => bail!("ga:sectionOrder must be an integer, not {other}"),
    }
}
