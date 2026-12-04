//! Chapters and sections declared in the pinned revision.
use {
    super::{ChapterIri, ChapterRoute, ChapterSectionIri},
    crate::publication::{term, view::RevisionView},
    anyhow::{Context, Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";
/// Most chapters a website may declare.
const MAX_CHAPTERS: usize = 16;
/// Most sections a website may declare.
const MAX_SECTIONS: usize = 128;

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
pub(crate) struct ChapterSection {
    pub(crate) iri:         ChapterSectionIri,
    pub(crate) label:       String,
    pub(crate) description: Option<String>,
    pub(crate) chapter:     ChapterIri,
    /// Only pages of this class are listed and counted, when given.
    pub(crate) page_class:  Option<NamedNode>,
}

/// Every declared chapter and section, each list in display order; empty
/// until read.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChapterCatalogue {
    // bounded: MAX_CHAPTERS and MAX_SECTIONS declarations.
    chapters: Vec<Chapter>,
    sections: Vec<ChapterSection>,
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
        let sections = Self::sections(view, &chapters).await?;
        Ok(Self { chapters, sections })
    }

    async fn sections(
        view: &RevisionView,
        chapters: &[Chapter],
    ) -> Result<Vec<ChapterSection>> {
        let mut sections: Vec<ChapterSection> = Vec::new();
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?s ?label ?order ?chapter ?class \
                 ?description WHERE {{ {} {} {} {} OPTIONAL {{ {} }} OPTIONAL \
                 {{ {} }} }} ORDER BY ?order ?s",
                view.pattern(&format!("?s a {}", term("Section")), 0),
                view.pattern(&format!("?s <{RDFS_LABEL}> ?label"), 1),
                view.pattern(&format!("?s {} ?order", term("sectionOrder")), 2),
                view.pattern(&format!("?s {} ?chapter", term("sectionOf")), 3),
                view.pattern(
                    &format!("?s {} ?class", term("sectionPageClass")),
                    4
                ),
                view.pattern(
                    &format!("?s <{DCT_DESCRIPTION}> ?description"),
                    5
                ),
            ))
            .await?;
        while let Some(row) = rows.next().await? {
            let iri = ChapterSectionIri::new(named(&row["s"])?);
            ensure!(
                !sections.iter().any(|section| section.iri == iri),
                "section {iri} declares more than one label, order, chapter, \
                 page class or description"
            );
            ensure!(
                sections.len() < MAX_SECTIONS,
                "website declares more than {MAX_SECTIONS} sections"
            );
            let chapter = ChapterIri::new(named(&row["chapter"])?);
            ensure!(
                chapters.iter().any(|candidate| candidate.iri == chapter),
                "section {iri} belongs to undeclared chapter {chapter}"
            );
            integer(&row["order"])?;
            sections.push(ChapterSection {
                label: text(&row["label"])?,
                description: row.get("description").map(text).transpose()?,
                page_class: row.get("class").map(named).transpose()?,
                chapter,
                iri,
            });
        }
        Ok(sections)
    }

    /// Chapters in header tab order.
    pub(crate) fn chapters(&self) -> &[Chapter] { &self.chapters }

    pub(crate) fn chapter(&self, iri: &ChapterIri) -> Option<&Chapter> {
        self.chapters.iter().find(|chapter| &chapter.iri == iri)
    }

    pub(crate) fn section(
        &self,
        iri: &ChapterSectionIri,
    ) -> Option<&ChapterSection> {
        self.sections.iter().find(|section| &section.iri == iri)
    }

    /// The sections of one chapter, in sidebar order.
    pub(crate) fn sections_of<'a>(
        &'a self,
        chapter: &'a ChapterIri,
    ) -> impl Iterator<Item = &'a ChapterSection> {
        self.sections
            .iter()
            .filter(move |section| &section.chapter == chapter)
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
