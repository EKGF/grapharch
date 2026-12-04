//! Which chapter and subsection each selected page belongs to.
use {
    super::super::catalog::Page,
    crate::publication::{
        chapter::{ChapterCatalogue, ChapterInventory, ChapterIri, Membership},
        render::model::Plan,
    },
    anyhow::{Result, ensure},
    std::collections::{BTreeMap, BTreeSet},
};

/// One selected page placed in a chapter.
pub(super) struct Placed {
    pub(super) membership: Membership,
    pub(super) title:      String,
    pub(super) route:      String,
    pub(super) order:      u32,
    pub(super) parent:     Option<String>,
    /// The page's `ga:navigationHint`, shown as a tooltip.
    pub(super) hint:       Option<String>,
}

/// The selected pages of every chapter other than Documentation, and which
/// chapters have content; empty until read.
#[derive(Default)]
pub(in crate::publication::render::website) struct Chapters {
    pub(super) catalogue: ChapterCatalogue,
    // bounded: the selected website page budget.
    pub(super) pages:     BTreeMap<String, Placed>,
    // bounded: one edge per selected sectioned page.
    pub(super) children:  BTreeMap<String, Vec<String>>,
    // bounded: declared chapters.
    pub(super) present:   BTreeSet<ChapterIri>,
    pub(super) shortcuts: super::shortcut::Shortcuts,
    /// Pages of the Project chapter, which a project theme lays out as
    /// project pages.
    // bounded: the selected website page budget.
    pub(super) project: BTreeSet<String>,
}

impl Chapters {
    pub(in crate::publication::render::website) async fn read(
        plan: &Plan,
        pages: &BTreeMap<String, Page>,
    ) -> Result<Self> {
        let catalogue = ChapterCatalogue::read(&plan.source).await?;
        let inventory =
            ChapterInventory::read(&plan.source, &catalogue).await?;
        let hints = Self::hints(plan).await?;
        let mut present = BTreeSet::new();
        let mut placed = BTreeMap::new();
        let mut project = BTreeSet::new();
        for page in pages.values().filter(|page| !page.asset) {
            let mut membership =
                inventory.membership(&page.id).cloned().ok_or_else(|| {
                    anyhow::anyhow!("selected page {} has no chapter", page.id)
                })?;
            // A page hidden from navigation keeps its chapter but is not
            // an entry of the chapter's sidebar.
            membership.listed &= !page.hidden;
            present.insert(membership.chapter.clone());
            if membership.chapter == ChapterIri::project() {
                project.insert(page.id.as_str().to_owned());
                continue
            }
            if membership.chapter == ChapterIri::documentation() {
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
        present.extend(shortcuts.chapters().cloned());
        let chapters = Self {
            catalogue,
            pages: placed,
            children,
            present,
            shortcuts,
            project,
        };
        ensure!(
            chapters.present.contains(&ChapterIri::documentation()) ||
                pages.values().all(|page| page.asset),
            "a website with pages needs a Documentation chapter page"
        );
        Ok(chapters)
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
    /// site with a Project chapter, only that chapter's pages are; `None`
    /// leaves the decision to the theme.
    pub(in crate::publication::render::website) fn project_layout(
        &self,
        page: &str,
    ) -> Option<bool> {
        (!self.project.is_empty()).then(|| self.project.contains(page))
    }

    /// The chapter of a selected page other than Documentation.
    pub(in crate::publication::render::website) fn chapter(
        &self,
        page: &str,
    ) -> Option<&ChapterIri> {
        self.pages.get(page).map(|page| &page.membership.chapter)
    }

    /// Whether the page belongs to a chapter other than Documentation, whose
    /// sidebar and tab this module renders.
    pub(in crate::publication::render::website) fn contains(
        &self,
        page: &str,
    ) -> bool {
        self.pages.contains_key(page)
    }
}
