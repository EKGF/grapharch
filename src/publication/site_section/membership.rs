//! The section facts of the pages in a pinned revision.
use {
    super::{SectionCatalogue, SectionIri, SubsectionIri},
    crate::publication::{term, view::RevisionView},
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
    std::collections::BTreeMap,
};

/// Most pages that may carry section facts in one revision.
const MAX_PAGES: usize = 65_536;

/// Where one page belongs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Membership {
    pub(crate) section:    SectionIri,
    pub(crate) subsection: Option<SubsectionIri>,
    /// The page heads its subsection (`ga:SubsectionIndexPage`).
    pub(crate) index:      bool,
    /// The page is its section's landing page (`ga:SectionLandingPage`).
    pub(crate) landing:    bool,
    /// The page is of its subsection's page class, or the subsection lists
    /// every page.
    pub(crate) listed:     bool,
}

impl Membership {
    /// Whether the section's landing page counts this page as an entry.
    pub(crate) fn counted(&self) -> bool {
        self.subsection.is_some() && self.listed && !self.index
    }
}

/// Every page with a section fact.
#[derive(Debug, Default)]
pub(crate) struct SectionInventory {
    // bounded: MAX_PAGES pages.
    pages: BTreeMap<NamedNode, Membership>,
}

impl SectionInventory {
    pub(crate) async fn read(
        view: &RevisionView,
        catalogue: &SectionCatalogue,
    ) -> Result<Self> {
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT DISTINCT ?page ?section ?subsection ?index ?landing \
                 ?listed WHERE {{ {{ {} }} UNION {{ {} OPTIONAL {{ {} {} \
                 BIND(true AS ?listed) }} }} OPTIONAL {{ {} BIND(true AS \
                 ?index) }} OPTIONAL {{ {} BIND(true AS ?landing) }} }} ORDER \
                 BY ?page",
                view.pattern(
                    &format!("?page {} ?section", term("siteSection")),
                    0
                ),
                view.pattern(
                    &format!("?page {} ?subsection", term("siteSubsection")),
                    1
                ),
                view.pattern(
                    &format!(
                        "?subsection {} ?class",
                        term("subsectionPageClass")
                    ),
                    2
                ),
                view.pattern("?page a ?class", 3),
                view.pattern(
                    &format!("?page a {}", term("SubsectionIndexPage")),
                    4
                ),
                view.pattern(
                    &format!("?page a {}", term("SectionLandingPage")),
                    5
                ),
            ))
            .await?;
        let mut inventory = Self::default();
        while let Some(row) = rows.next().await? {
            let page = named(&row["page"])?;
            let flag = |name: &str| row.get(name).is_some();
            let membership = if let Some(subsection) = row.get("subsection") {
                let iri = SubsectionIri::new(named(subsection)?);
                let declared = catalogue.subsection(&iri).ok_or_else(|| {
                    anyhow::anyhow!(
                        "page {page} is placed in undeclared website \
                         subsection {iri}"
                    )
                })?;
                Membership {
                    section:    declared.section.clone(),
                    listed:     declared.page_class.is_none() || flag("listed"),
                    subsection: Some(iri),
                    index:      flag("index"),
                    landing:    flag("landing"),
                }
            } else {
                let iri = SectionIri::new(named(&row["section"])?);
                ensure!(
                    catalogue.section(&iri).is_some(),
                    "page {page} is placed in undeclared website section {iri}"
                );
                Membership {
                    section:    iri,
                    subsection: None,
                    index:      flag("index"),
                    landing:    flag("landing"),
                    listed:     true,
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
                prior.section == membership.section,
                "page {page} is placed in both {} and {}",
                prior.section,
                membership.section
            );
            match (&prior.subsection, &membership.subsection) {
                (Some(left), Some(right)) if left != right => {
                    bail!("page {page} is placed in both {left} and {right}")
                },
                (None, Some(_)) => prior.subsection = membership.subsection,
                _ => {},
            }
            prior.listed &= membership.listed;
            return Ok(());
        }
        ensure!(
            self.pages.len() < MAX_PAGES,
            "more than {MAX_PAGES} pages carry website section facts"
        );
        self.pages.insert(page, membership);
        Ok(())
    }

    pub(crate) fn membership(&self, page: &NamedNode) -> Option<&Membership> {
        self.pages.get(page)
    }

    pub(crate) fn iter(
        &self,
    ) -> impl Iterator<Item = (&NamedNode, &Membership)> {
        self.pages.iter()
    }
}

fn named(term: &Term) -> Result<NamedNode> {
    match term {
        Term::NamedNode(node) => Ok(node.clone()),
        other => bail!("website section facts must name IRIs, not {other}"),
    }
}
