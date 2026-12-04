//! Chapters and subsections declared in the pinned revision.
use {
    super::{ChapterIri, ChapterRoute, SubsectionIri},
    crate::publication::{term, view::RevisionView},
    anyhow::{Context, Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";
/// Most chapters a website may declare.
const MAX_CHAPTERS: usize = 16;
/// Most subsections a website may declare.
const MAX_SUBSECTIONS: usize = 128;

/// One primary chapter.
#[derive(Clone, Debug)]
pub(crate) struct Chapter {
    pub(crate) iri:         ChapterIri,
    pub(crate) label:       String,
    pub(crate) description: Option<String>,
    pub(crate) route:       ChapterRoute,
}

/// One kind of content within a chapter.
#[derive(Clone, Debug)]
pub(crate) struct Subsection {
    pub(crate) iri:         SubsectionIri,
    pub(crate) label:       String,
    pub(crate) description: Option<String>,
    pub(crate) chapter:     ChapterIri,
    /// Only pages of this class are listed and counted, when given.
    pub(crate) page_class:  Option<NamedNode>,
}

/// Every declared chapter and subsection, each list in display order; empty
/// until read.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChapterCatalogue {
    // bounded: MAX_CHAPTERS and MAX_SUBSECTIONS declarations.
    chapters:    Vec<Chapter>,
    subsections: Vec<Subsection>,
}

impl ChapterCatalogue {
    pub(crate) async fn read(view: &RevisionView) -> Result<Self> {
        let mut chapters: Vec<Chapter> = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s ?label ?order ?route ?description WHERE \
                 {{ {} {} {} {} OPTIONAL {{ {} }} }} ORDER BY ?order ?s",
                view.pattern(&format!("?s a {}", term("Chapter")), 0),
                view.pattern(&format!("?s <{RDFS_LABEL}> ?label"), 1),
                view.pattern(&format!("?s {} ?order", term("sectionOrder")), 2),
                view.pattern(&format!("?s {} ?route", term("chapterRoute")), 3),
                view.pattern(
                    &format!("?s <{DCT_DESCRIPTION}> ?description"),
                    4
                ),
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let iri = ChapterIri::new(named(&row["s"])?);
            ensure!(
                !chapters.iter().any(|chapter| chapter.iri == iri),
                "chapter {iri} declares more than one label, order, route or \
                 description"
            );
            ensure!(
                chapters.len() < MAX_CHAPTERS,
                "website declares more than {MAX_CHAPTERS} chapters"
            );
            // The query orders by it; it must be a number to do so.
            integer(&row["order"])?;
            chapters.push(Chapter {
                label: text(&row["label"])?,
                description: row.get("description").map(text).transpose()?,
                route: ChapterRoute::try_new(&route(&row["route"])?)
                    .with_context(|| format!("chapter {iri}"))?,
                iri,
            });
        }
        for required in [ChapterIri::documentation(), ChapterIri::repository()]
        {
            ensure!(
                chapters.iter().any(|chapter| chapter.iri == required),
                "the chapter catalogue lacks {required}"
            );
        }
        let subsections = Self::subsections(view, &chapters).await?;
        Ok(Self { chapters, subsections })
    }

    async fn subsections(
        view: &RevisionView,
        chapters: &[Chapter],
    ) -> Result<Vec<Subsection>> {
        let mut subsections: Vec<Subsection> = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s ?label ?order ?chapter ?class \
                 ?description WHERE {{ {} {} {} {} OPTIONAL {{ {} }} OPTIONAL \
                 {{ {} }} }} ORDER BY ?order ?s",
                view.pattern(&format!("?s a {}", term("SiteSubsection")), 0),
                view.pattern(&format!("?s <{RDFS_LABEL}> ?label"), 1),
                view.pattern(&format!("?s {} ?order", term("sectionOrder")), 2),
                view.pattern(
                    &format!("?s {} ?chapter", term("subsectionOf")),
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
                "subsection {iri} declares more than one label, order, \
                 chapter, page class or description"
            );
            ensure!(
                subsections.len() < MAX_SUBSECTIONS,
                "website declares more than {MAX_SUBSECTIONS} subsections"
            );
            let chapter = ChapterIri::new(named(&row["chapter"])?);
            ensure!(
                chapters.iter().any(|candidate| candidate.iri == chapter),
                "subsection {iri} belongs to undeclared chapter {chapter}"
            );
            integer(&row["order"])?;
            subsections.push(Subsection {
                label: text(&row["label"])?,
                description: row.get("description").map(text).transpose()?,
                page_class: row.get("class").map(named).transpose()?,
                chapter,
                iri,
            });
        }
        Ok(subsections)
    }

    /// Chapters in header tab order.
    pub(crate) fn chapters(&self) -> &[Chapter] { &self.chapters }

    pub(crate) fn chapter(&self, iri: &ChapterIri) -> Option<&Chapter> {
        self.chapters.iter().find(|chapter| &chapter.iri == iri)
    }

    pub(crate) fn subsection(
        &self,
        iri: &SubsectionIri,
    ) -> Option<&Subsection> {
        self.subsections
            .iter()
            .find(|subsection| &subsection.iri == iri)
    }

    /// The subsections of one chapter, in sidebar order.
    pub(crate) fn subsections_of<'a>(
        &'a self,
        chapter: &'a ChapterIri,
    ) -> impl Iterator<Item = &'a Subsection> {
        self.subsections
            .iter()
            .filter(move |subsection| &subsection.chapter == chapter)
    }
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("chapter facts must name IRIs, not {other}"),
    }
}

fn text(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal) if !literal.value().trim().is_empty() => {
            Ok(literal.value().to_owned())
        },
        other => bail!("chapter text must be nonempty, not {other}"),
    }
}

fn route(term: &Term) -> Result<String> {
    match term {
        Term::Literal(literal) => Ok(literal.value().to_owned()),
        other => bail!("ga:chapterRoute must be a literal, not {other}"),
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
