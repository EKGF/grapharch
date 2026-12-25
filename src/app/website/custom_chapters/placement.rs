//! Placing a configured website's authored pages in its custom chapters,
//! as resolved chapter and section facts the chapter catalogue reads.
use {
    super::declaration::{ChapterDeclaration, SectionDeclaration},
    anyhow::Result,
    grapharch_core::{
        AUTHORED_MAX_PAGES,
        dataset::identity,
        namespace::{RDF_TYPE, term},
        site_issue::SiteIssue,
        view::RevisionView,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::collections::BTreeMap,
};

const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const DCT_DESCRIPTION: &str = "http://purl.org/dc/terms/description";

/// An authored page no documentor placed in a section.
pub(super) struct AuthoredPage {
    pub(super) id:     NamedNode,
    pub(super) path:   String,
    pub(super) route:  Option<String>,
    pub(super) parent: bool,
}

impl AuthoredPage {
    /// Every authored page without a chapter or section, in path order,
    /// and the routes every page already claims.
    pub(super) async fn read(
        view: &RevisionView,
    ) -> Result<(Vec<Self>, Vec<String>)> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page ?path ?route ?sectioned ?placed \
                 ?parent WHERE {{ {} OPTIONAL {{ {} }} OPTIONAL {{ {} }} \
                 OPTIONAL {{ {} BIND(true AS ?sectioned) }} OPTIONAL {{ {} \
                 BIND(true AS ?placed) }} OPTIONAL {{ {} BIND(true AS \
                 ?parent) }} }} ORDER BY ?path ?page",
                view.pattern(&format!("?page a {}", term("Page")), 0),
                view.pattern(&format!("?page {} ?path", term("sourcePath")), 1),
                view.pattern(&format!("?page {} ?route", term("route")), 2),
                view.pattern(&format!("?page {} ?section", term("section")), 3),
                view.pattern(&format!("?page {} ?chapter", term("chapter")), 5),
                view.pattern(&format!("?page {} ?up", term("parentTopic")), 4),
            ))
            .await?;
        let mut pages: Vec<Self> = Vec::new(); // bounded: AUTHORED_MAX_PAGES.
        // bounded: one route per page of the website page budget.
        let mut routes = Vec::new();
        while let Some(row) = rows.next().await? {
            if let Some(Term::Literal(route)) = row.get("route") {
                routes.push(route.value().to_owned());
            }
            let (Term::NamedNode(id), Some(Term::Literal(path))) =
                (&row["page"], row.get("path"))
            else {
                continue;
            };
            if row.get("placed").is_some() ||
                row.get("sectioned").is_some() ||
                pages.last().is_some_and(|last| &last.id == id)
            {
                continue;
            }
            // The website has no room for the others, which are reported
            // when its pages are placed.
            if pages.len() >= AUTHORED_MAX_PAGES {
                continue;
            }
            pages.push(Self {
                id:     id.clone(),
                path:   path.value().to_owned(),
                route:  match row.get("route") {
                    Some(Term::Literal(route)) => {
                        Some(route.value().to_owned())
                    },
                    _ => None,
                },
                parent: row.get("parent").is_some(),
            });
        }
        Ok((pages, routes))
    }

    fn within(&self, path: &str) -> bool {
        self.path == path ||
            self.path
                .strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    /// Whether the page heads the folder `path`.
    fn heads(&self, path: &str) -> bool {
        grapharch_core::page::PageFormat::stem(&self.path)
            .and_then(|stem| stem.strip_prefix(path)?.strip_prefix('/'))
            .is_some_and(|name| matches!(name, "README" | "readme" | "index"))
    }
}

/// The resolved facts of the accepted chapters and their pages.
pub(super) struct Placement<'a> {
    pub(super) project:  &'a NamedNode,
    pub(super) chapters: &'a [ChapterDeclaration],
    pub(super) sections: &'a [SectionDeclaration],
    /// Each chapter's own page at its route, which is its landing page.
    pub(super) landings: &'a [(NamedNode, NamedNode)],
}

impl Placement<'_> {
    /// The landing page of each chapter one of whose pages has the
    /// chapter's route. A chapter whose route another page has takes the
    /// first free route numbered beside it.
    pub(super) fn landings(
        chapters: &mut [ChapterDeclaration],
        sections: &[SectionDeclaration],
        pages: &[AuthoredPage],
        builtin: &[String],
        routes: &[String],
        issues: &mut Vec<SiteIssue>,
    ) -> Result<Vec<(NamedNode, NamedNode)>> {
        let mut landings = Vec::new(); // bounded: one per chapter.
        for index in 0..chapters.len() {
            let route = chapters[index].route.as_str().to_owned();
            let own = pages.iter().find(|page| {
                page.route.as_deref() == Some(route.as_str()) &&
                    sections.iter().any(|section| {
                        section.chapter == chapters[index].iri &&
                            section
                                .paths
                                .iter()
                                .any(|path| page.within(path))
                    })
            });
            if let Some(page) = own {
                landings.push((chapters[index].iri.clone(), page.id.clone()));
                continue;
            }
            let others: Vec<String> = builtin
                .iter()
                .cloned()
                .chain(
                    chapters
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != index)
                        .map(|(_, chapter)| chapter.route.as_str().to_owned()),
                )
                .collect(); // bounded: the chapter budget.
            let (free, renumbered) =
                super::declaration::Declarations::free(&route, &others, routes);
            if renumbered {
                issues.push(SiteIssue::InvalidChapterDeclaration {
                    declaration: chapters[index].iri.clone(),
                    problem:     format!(
                        "its route {route} is the route of a page outside the \
                         chapter; \"{free}\" is used"
                    ),
                });
                chapters[index].route =
                    grapharch_core::chapter::ChapterRoute::try_new(&free)?;
            }
        }
        Ok(landings)
    }

    fn chapter_node(&self, declaration: &NamedNode) -> NamedNode {
        identity("custom-chapter", &[
            self.project.as_str(),
            declaration.as_str(),
        ])
    }

    fn section_node(&self, declaration: &NamedNode) -> NamedNode {
        identity("custom-section", &[
            self.project.as_str(),
            declaration.as_str(),
        ])
    }

    /// The facts of every chapter with pages, recording each chapter and
    /// section without pages and each page two sections claim.
    pub(super) fn quads(
        &self,
        pages: &[AuthoredPage],
        issues: &mut Vec<SiteIssue>,
    ) -> Vec<Quad> {
        // Sections in tab, then sidebar order: a page joins the first.
        let order = |section: &&SectionDeclaration| {
            let chapter = self
                .chapters
                .iter()
                .find(|chapter| chapter.iri == section.chapter)
                .expect("sections belong to accepted chapters");
            (
                chapter.order,
                chapter.iri.clone(),
                section.order,
                section.iri.clone(),
            )
        };
        let mut sections: Vec<&SectionDeclaration> =
            self.sections.iter().collect(); // bounded: MAX_SECTIONS.
        sections.sort_by_key(order);
        // bounded: one entry per authored page.
        let mut claimed: BTreeMap<&NamedNode, &NamedNode> = BTreeMap::new();
        // bounded: one list per section, each of authored pages.
        let mut members: BTreeMap<&NamedNode, Vec<&AuthoredPage>> =
            BTreeMap::new();
        for section in &sections {
            for page in pages.iter().filter(|page| {
                section.paths.iter().any(|path| page.within(path))
            }) {
                if let Some(first) = claimed.get(&page.id) {
                    if *first != &section.iri {
                        issues.push(SiteIssue::InvalidChapterDeclaration {
                            declaration: section.iri.clone(),
                            problem:     format!(
                                "its page {} is already in section {first}, \
                                 where it stays",
                                page.path
                            ),
                        });
                    }
                    continue;
                }
                claimed.insert(&page.id, &section.iri);
                members.entry(&section.iri).or_default().push(page);
            }
        }
        let mut quads = Vec::new(); // bounded: facts of the declared pages.
        for chapter in self.chapters {
            let mut placed = false;
            for section in sections.iter().filter(|s| s.chapter == chapter.iri)
            {
                let Some(pages) = members.get(&section.iri) else {
                    if !section.paths.is_empty() {
                        issues.push(SiteIssue::InvalidChapterDeclaration {
                            declaration: section.iri.clone(),
                            problem:     format!(
                                "no page lies at {}; the section is omitted",
                                section.paths.join(", ")
                            ),
                        });
                    }
                    continue;
                };
                placed = true;
                self.section(&mut quads, chapter, section, pages);
            }
            if placed {
                self.chapter(&mut quads, chapter);
            } else {
                issues.push(SiteIssue::EmptyChapter {
                    declaration: chapter.iri.clone(),
                });
            }
        }
        quads
    }

    fn chapter(&self, quads: &mut Vec<Quad>, chapter: &ChapterDeclaration) {
        let node = self.chapter_node(&chapter.iri);
        let mut facts: Vec<(NamedNode, Term)> = vec![
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("CustomChapter").into(),
            ),
            (
                NamedNode::new_unchecked(RDFS_LABEL),
                Literal::new_simple_literal(&chapter.label).into(),
            ),
            (
                term("sectionOrder"),
                Literal::from(chapter.order).into(),
            ),
            (
                term("chapterRoute"),
                Literal::new_simple_literal(chapter.route.as_str()).into(),
            ),
            (
                term("chapterDeclaration"),
                chapter.iri.clone().into(),
            ),
        ];
        if let Some(description) = &chapter.description {
            facts.push((
                NamedNode::new_unchecked(DCT_DESCRIPTION),
                Literal::new_simple_literal(description).into(),
            ));
        }
        quads.extend(facts.into_iter().map(|(predicate, object)| {
            Quad::new(
                node.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        }));
    }

    fn section(
        &self,
        quads: &mut Vec<Quad>,
        chapter: &ChapterDeclaration,
        section: &SectionDeclaration,
        pages: &[&AuthoredPage],
    ) {
        let node = self.section_node(&section.iri);
        let facts: [(NamedNode, Term); 4] = [
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("CustomSection").into(),
            ),
            (
                NamedNode::new_unchecked(RDFS_LABEL),
                Literal::new_simple_literal(&section.label).into(),
            ),
            (
                term("sectionOrder"),
                Literal::from(section.order).into(),
            ),
            (
                term("sectionOf"),
                self.chapter_node(&chapter.iri).into(),
            ),
        ];
        quads.extend(facts.into_iter().map(|(predicate, object)| {
            Quad::new(
                node.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        }));
        // The README or index page of a named folder heads the section,
        // else its first page in path order.
        let landing = self
            .landings
            .iter()
            .find(|(owner, _)| owner == &chapter.iri)
            .map(|(_, page)| page);
        let index = pages
            .iter()
            .find(|page| Some(&page.id) == landing)
            .or_else(|| {
                pages.iter().find(|page| {
                    section.paths.iter().any(|path| page.heads(path))
                })
            })
            .unwrap_or(&pages[0]);
        for page in pages {
            let mut put = |predicate: NamedNode, object: Term| {
                quads.push(Quad::new(
                    page.id.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ));
            };
            put(term("section"), node.clone().into());
            if Some(&page.id) == landing {
                put(
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("ChapterLandingPage").into(),
                );
                put(
                    term("chapter"),
                    self.chapter_node(&chapter.iri).into(),
                );
            }
            if page.id == index.id {
                put(
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("SectionIndexPage").into(),
                );
            } else if !page.parent {
                put(term("parentTopic"), index.id.clone().into());
            }
        }
    }
}
