//! Which chapter and section each selected page belongs to.
use {
    super::{
        super::catalog::Page,
        closed_items::ClosedItems,
        sidebar::SectionTree,
    },
    anyhow::Result,
    grapharch_core::{
        chapter::{
            ChapterCatalogue,
            ChapterInventory,
            ChapterIri,
            ChapterSectionIri,
            Membership,
            OmittedChapters,
            SpecifiedPages,
        },
        dataset::identity,
    },
    grapharch_render_engine::model::Plan,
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
    /// The page's `ga:titleBadge`.
    pub(super) badge:      Option<String>,
    /// Whether the page is about a thing with a rail of parts, whose
    /// sidebar item says what kind of thing it is.
    pub(super) railed:     bool,
    /// Whether a specification documents the page's subject, so that the
    /// Specs chapter lists it and its section does not.
    pub(super) specified:  bool,
}

/// The selected pages of every chapter other than Documentation, and which
/// chapters have content; empty until read.
#[derive(Default)]
pub(crate) struct Chapters {
    pub(super) catalogue: ChapterCatalogue,
    // bounded: the selected website page budget.
    pub(super) pages:     BTreeMap<String, Placed>,
    // bounded: one edge per selected sectioned page.
    pub(super) children:  BTreeMap<String, Vec<String>>,
    /// How the pages of each section are listed.
    // bounded: declared sections.
    pub(super) sections: Vec<(ChapterSectionIri, SectionTree)>,
    /// The sidebar items that pages at the same depth share.
    pub(super) closed:    ClosedItems,
    // bounded: declared chapters.
    pub(super) present:   BTreeSet<ChapterIri>,
    pub(super) shortcuts: super::shortcut::Shortcuts,
    /// The address of each chapter's own overview page.
    // bounded: declared chapters.
    pub(super) landings: BTreeMap<ChapterIri, String>,
    /// Pages of the Project chapter, which a project theme lays out as
    /// project pages.
    // bounded: the selected website page budget.
    pub(super) project: BTreeSet<String>,
    /// The chapters the website's profile omits.
    pub(super) omitted:   OmittedChapters,
}

impl Chapters {
    pub(crate) async fn read(
        plan: &Plan,
        pages: &BTreeMap<String, Page>,
    ) -> Result<Self> {
        let catalogue = ChapterCatalogue::read(&plan.source).await?;
        // Collection reported any invalid omission.
        let (omitted, _) =
            OmittedChapters::read(&plan.source, Some(&plan.profile)).await?;
        let inventory =
            ChapterInventory::read(&plan.source, &catalogue).await?;
        let specifications = SpecifiedPages::read(&plan.source).await?;
        let hints = Self::values(plan, "navigationHint").await?;
        let badges = Self::values(plan, "titleBadge").await?;
        let rails = Self::values(plan, "pageRail").await?;
        let mut present = BTreeSet::new();
        let mut placed = BTreeMap::new();
        let mut project = BTreeSet::new();
        for page in pages.values().filter(|page| !page.asset) {
            let mut membership =
                inventory.membership(&page.id).cloned().ok_or_else(|| {
                    anyhow::anyhow!("selected page {} has no chapter", page.id)
                })?;
            // A page hidden from navigation keeps its chapter but is not
            // an entry of the chapter's sidebar; neither is a page whose
            // subject a specification documents.
            let specified = membership.section.is_some() &&
                !membership.index &&
                specifications.contains(&page.id);
            membership.listed &= !page.hidden && !specified;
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
                badge: badges.get(page.id.as_str()).cloned(),
                railed: rails.contains_key(page.id.as_str()),
                specified,
            });
        }
        let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, page) in &placed {
            let Some(parent) = &page.parent else { continue };
            let Some(owner) = placed.get(parent) else {
                continue
            };
            if page.membership.listed &&
                page.membership.section.is_some() &&
                owner.membership.section == page.membership.section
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
        let landings = catalogue
            .chapters()
            .iter()
            .filter_map(|chapter| {
                let id = identity("section-landing", &[
                    plan.project.as_str(),
                    chapter.iri.as_str(),
                ]);
                let page = pages.get(id.as_str())?;
                Some((chapter.iri.clone(), page.route.clone()))
            })
            .collect();
        present.extend(shortcuts.chapters().cloned());
        present.retain(|chapter| omitted.shows(chapter));
        Ok(Self {
            catalogue,
            sections: SectionTree::all(&placed),
            pages: placed,
            children,
            closed: ClosedItems::default(),
            present,
            shortcuts,
            landings,
            project,
            omitted,
        })
    }

    /// The value of `property` of every page that states one.
    pub(crate) async fn values(
        plan: &Plan,
        property: &str,
    ) -> Result<BTreeMap<String, String>> {
        let mut rows = plan
            .dataset
            .select(format!(
                "SELECT ?page ?value WHERE {{ {} }}",
                plan.source.pattern(
                    &format!(
                        "?page {} ?value",
                        grapharch_core::namespace::term(property)
                    ),
                    0
                )
            ))
            .await?;
        let mut values = BTreeMap::new(); // bounded: one per generated page.
        while let Some(row) = rows.next().await? {
            let oxrdf::Term::NamedNode(page) = &row["page"] else {
                continue
            };
            let value = match &row["value"] {
                oxrdf::Term::Literal(value) => value.value(),
                oxrdf::Term::NamedNode(value) => value.as_str(),
                _ => continue,
            };
            values.insert(page.as_str().to_owned(), value.to_owned());
        }
        Ok(values)
    }

    /// Whether a project theme lays the page out as a project page: in a
    /// site with a Project chapter, only that chapter's pages are; `None`
    /// leaves the decision to the theme.
    pub(crate) fn project_layout(&self, page: &str) -> Option<bool> {
        (!self.project.is_empty()).then(|| self.project.contains(page))
    }

    /// The chapter of a selected page other than Documentation.
    pub(crate) fn chapter(&self, page: &str) -> Option<&ChapterIri> {
        self.pages.get(page).map(|page| &page.membership.chapter)
    }

    /// Whether the page belongs to a chapter other than Documentation, whose
    /// sidebar and tab this module renders.
    pub(crate) fn contains(&self, page: &str) -> bool {
        self.pages.contains_key(page)
    }
}

impl Chapters {
    /// Whether the website shows `chapter`, which its profile can omit.
    pub(crate) fn shows(&self, chapter: &ChapterIri) -> bool {
        self.omitted.shows(chapter)
    }

    /// Whether `page` is a project page, of the Project chapter.
    pub(crate) fn is_project(&self, page: &str) -> bool {
        self.project.contains(page)
    }

    /// Whether `chapter` has a sidebar of its own in this website: always
    /// Documentation, and each shown chapter with sections and pages.
    pub(crate) fn has_sidebar(&self, chapter: &ChapterIri) -> bool {
        *chapter == ChapterIri::documentation() ||
            (self.present.contains(chapter) &&
                self.catalogue.sections_of(chapter).next().is_some())
    }

    /// The shown custom chapter accepted from the declaration `iri`.
    pub(crate) fn declared(&self, iri: &str) -> Option<ChapterIri> {
        self.catalogue
            .chapters()
            .iter()
            .find(|chapter| {
                chapter
                    .declaration
                    .as_ref()
                    .is_some_and(|declaration| declaration.as_str() == iri)
            })
            .map(|chapter| chapter.iri.clone())
            .filter(|chapter| self.present.contains(chapter))
    }

    /// The tab label of `chapter`.
    pub(crate) fn label(&self, chapter: &ChapterIri) -> &str {
        if chapter == &ChapterIri::specs() &&
            self.shortcuts.route(chapter).is_some()
        {
            return "Spec";
        }
        self.catalogue
            .chapter(chapter)
            .map_or("Documentation", |chapter| chapter.label.as_str())
    }

    /// The tab position of `chapter`.
    pub(crate) fn position(&self, chapter: &ChapterIri) -> usize {
        self.catalogue
            .chapters()
            .iter()
            .position(|candidate| &candidate.iri == chapter)
            .unwrap_or(usize::MAX)
    }
}
