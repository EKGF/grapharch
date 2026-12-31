//! The chapter facts of the pages in a pinned revision.
use {
    super::{ChapterCatalogue, ChapterIri, ChapterSectionIri},
    crate::{namespace::term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most pages that may carry chapter facts in one revision.
const MAX_PAGES: usize = 65_536;

/// Where one page belongs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Membership {
    pub chapter: ChapterIri,
    pub section: Option<ChapterSectionIri>,
    /// The page heads its section (`ga:SectionIndexPage`).
    pub index:   bool,
    /// The page is its chapter's landing page (`ga:ChapterLandingPage`).
    pub landing: bool,
    /// The page is of its section's page class, or the section lists
    /// every page.
    pub listed:  bool,
    /// The page groups pages of its section (`ga:SectionGroupPage`).
    pub group:   bool,
}

impl Membership {
    /// Whether the chapter's landing page counts this page as an entry.
    pub fn counted(&self) -> bool {
        self.section.is_some() && self.listed && !self.index && !self.group
    }
}

/// Every page with a chapter fact.
#[derive(Debug, Default)]
pub struct ChapterInventory {
    // bounded: MAX_PAGES pages.
    pages: BTreeMap<NamedNode, Membership>,
}

impl ChapterInventory {
    pub async fn read(
        view: &RevisionView,
        catalogue: &ChapterCatalogue,
    ) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page ?chapter ?section ?index ?landing \
                 ?listed ?group WHERE {{ {{ {} }} UNION {{ {} OPTIONAL {{ {} \
                 {} BIND(true AS ?listed) }} }} OPTIONAL {{ {} BIND(true AS \
                 ?index) }} OPTIONAL {{ {} BIND(true AS ?landing) }} OPTIONAL \
                 {{ {} BIND(true AS ?group) }} }} ORDER BY ?page",
                view.pattern(&format!("?page {} ?chapter", term("chapter")), 0),
                view.pattern(&format!("?page {} ?section", term("section")), 1),
                view.pattern(
                    &format!("?section {} ?class", term("sectionPageClass")),
                    2
                ),
                view.pattern("?page a ?class", 3),
                view.pattern(
                    &format!("?page a {}", term("SectionIndexPage")),
                    4
                ),
                view.pattern(
                    &format!("?page a {}", term("ChapterLandingPage")),
                    5
                ),
                view.pattern(
                    &format!("?page a {}", term("SectionGroupPage")),
                    6
                ),
            ))
            .await?;
        let mut inventory = Self::default();
        while let Some(row) = rows.next().await? {
            let page = named(&row["page"])?;
            let flag = |name: &str| row.get(name).is_some();
            let membership = if let Some(section) = row.get("section") {
                let iri = ChapterSectionIri::new(named(section)?);
                let declared = catalogue.section(&iri).ok_or_else(|| {
                    anyhow::anyhow!(
                        "page {page} is placed in undeclared website section \
                         {iri}"
                    )
                })?;
                Membership {
                    chapter: declared.chapter.clone(),
                    listed:  declared.page_class.is_none() || flag("listed"),
                    section: Some(iri),
                    index:   flag("index"),
                    landing: flag("landing"),
                    group:   flag("group"),
                }
            } else {
                let iri = ChapterIri::new(named(&row["chapter"])?);
                ensure!(
                    catalogue.chapter(&iri).is_some(),
                    "page {page} is placed in undeclared chapter {iri}"
                );
                Membership {
                    chapter: iri,
                    section: None,
                    index:   flag("index"),
                    landing: flag("landing"),
                    listed:  true,
                    group:   flag("group"),
                }
            };
            inventory.insert(page, membership)?;
        }
        Ok(inventory)
    }

    fn insert(
        &mut self,
        page: NamedNode,
        membership: Membership,
    ) -> Result<()> {
        if let Some(prior) = self.pages.get_mut(&page) {
            ensure!(
                prior.chapter == membership.chapter,
                "page {page} is placed in both {} and {}",
                prior.chapter,
                membership.chapter
            );
            match (&prior.section, &membership.section) {
                (Some(left), Some(right)) if left != right => {
                    bail!("page {page} is placed in both {left} and {right}")
                },
                (None, Some(_)) => prior.section = membership.section,
                _ => {},
            }
            prior.listed &= membership.listed;
            return Ok(());
        }
        ensure!(
            self.pages.len() < MAX_PAGES,
            "more than {MAX_PAGES} pages carry chapter facts"
        );
        self.pages.insert(page, membership);
        Ok(())
    }

    pub fn membership(&self, page: &NamedNode) -> Option<&Membership> {
        self.pages.get(page)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&NamedNode, &Membership)> {
        self.pages.iter()
    }
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("chapter facts must name IRIs, not {other}"),
    }
}
