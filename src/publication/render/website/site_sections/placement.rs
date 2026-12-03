//! Which section and subsection each selected page belongs to.
use {
    super::super::catalog::Page,
    crate::publication::{
        render::model::Plan,
        site_section::{
            Membership,
            SectionCatalogue,
            SectionInventory,
            SectionIri,
        },
    },
    anyhow::{Result, ensure},
    std::collections::{BTreeMap, BTreeSet},
};

/// One selected page placed in a section.
pub(super) struct Placed {
    pub(super) membership: Membership,
    pub(super) title:      String,
    pub(super) route:      String,
    pub(super) order:      u32,
    pub(super) parent:     Option<String>,
    /// The page's `ga:navigationHint`, shown as a tooltip.
    pub(super) hint:       Option<String>,
}

/// The selected pages of every section other than Documentation, and which
/// sections have content; empty until read.
#[derive(Default)]
pub(in crate::publication::render::website) struct SiteSections {
    pub(super) catalogue: SectionCatalogue,
    // bounded: the selected website page budget.
    pub(super) pages:     BTreeMap<String, Placed>,
    // bounded: one edge per selected sectioned page.
    pub(super) children:  BTreeMap<String, Vec<String>>,
    // bounded: declared sections.
    pub(super) present:   BTreeSet<SectionIri>,
    pub(super) shortcuts: super::shortcut::Shortcuts,
    /// Pages of the Project section, which a project theme lays out as
    /// project pages.
    // bounded: the selected website page budget.
    pub(super) project: BTreeSet<String>,
}

impl SiteSections {
    pub(in crate::publication::render::website) async fn read(
        plan: &Plan,
        pages: &BTreeMap<String, Page>,
    ) -> Result<Self> {
        let catalogue = SectionCatalogue::read(&plan.source).await?;
        let inventory =
            SectionInventory::read(&plan.source, &catalogue).await?;
        let hints = Self::hints(plan).await?;
        let mut present = BTreeSet::new();
        let mut placed = BTreeMap::new();
        let mut project = BTreeSet::new();
        for page in pages.values().filter(|page| !page.asset) {
            let mut membership =
                inventory.membership(&page.id).cloned().ok_or_else(|| {
                    anyhow::anyhow!(
                        "selected page {} has no website section",
                        page.id
                    )
                })?;
            // A page hidden from navigation keeps its section but is not
            // an entry of the section's sidebar.
            membership.listed &= !page.hidden;
            present.insert(membership.section.clone());
            if membership.section == SectionIri::project() {
                project.insert(page.id.as_str().to_owned());
                continue
            }
            if membership.section == SectionIri::documentation() {
                continue
            }
            placed.insert(page.id.as_str().to_owned(), Placed {
                membership,
                title: page.title.clone(),
                route: page.route.clone(),
                order: page.order,
                parent: page.parent.as_ref().map(|p| p.as_str().to_owned()),
                hint: hints.get(page.id.as_str()).cloned(),
            });
        }
        let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, page) in &placed {
            let Some(parent) = &page.parent else { continue };
            let Some(owner) = placed.get(parent) else {
                continue
            };
            if page.membership.listed &&
                page.membership.subsection.is_some() &&
                owner.membership.subsection == page.membership.subsection
            {
                children.entry(parent.clone()).or_default().push(id.clone());
            }
        }
        for siblings in children.values_mut() {
            siblings.sort_by(|a, b| {
                let (a, b) = (&placed[a], &placed[b]);
                (a.order, &a.title, &a.route)
                    .cmp(&(b.order, &b.title, &b.route))
            });
        }
        let shortcuts = super::shortcut::Shortcuts::read(plan).await?;
        present.extend(shortcuts.sections().cloned());
        let sections = Self {
            catalogue,
            pages: placed,
            children,
            present,
            shortcuts,
            project,
        };
        ensure!(
            sections.present.contains(&SectionIri::documentation()) ||
                pages.values().all(|page| page.asset),
            "a website with pages needs a Documentation section page"
        );
        Ok(sections)
    }

    /// Every page's navigation hint.
    async fn hints(plan: &Plan) -> Result<BTreeMap<String, String>> {
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?page ?hint WHERE {{ {} }}",
                plan.source.pattern(
                    &format!(
                        "?page {} ?hint",
                        crate::publication::term("navigationHint")
                    ),
                    0
                )
            ))
            .await?;
        let mut hints = BTreeMap::new(); // bounded: one per generated page.
        while let Some(row) = rows.next().await? {
            if let (oxrdf::Term::NamedNode(page), oxrdf::Term::Literal(hint)) =
                (&row["page"], &row["hint"])
            {
                hints.insert(page.as_str().to_owned(), hint.value().to_owned());
            }
        }
        Ok(hints)
    }

    /// Whether a project theme lays the page out as a project page: in a
    /// site with a Project section, only that section's pages are; `None`
    /// leaves the decision to the theme.
    pub(in crate::publication::render::website) fn project_layout(
        &self,
        page: &str,
    ) -> Option<bool> {
        (!self.project.is_empty()).then(|| self.project.contains(page))
    }

    /// The section of a selected page other than Documentation.
    pub(in crate::publication::render::website) fn section(
        &self,
        page: &str,
    ) -> Option<&SectionIri> {
        self.pages.get(page).map(|page| &page.membership.section)
    }

    /// Whether the page belongs to a section other than Documentation, whose
    /// sidebar and tab this module renders.
    pub(in crate::publication::render::website) fn contains(
        &self,
        page: &str,
    ) -> bool {
        self.pages.contains_key(page)
    }
}
