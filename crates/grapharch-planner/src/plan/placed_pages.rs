//! Pages that a project places itself. A website has each page once, with all
//! its parts, so such a page is not placed a second time: it gets the place
//! that the project gives it.
use {
    super::{Selection, numbered_fragments},
    anyhow::{Result, bail},
    grapharch_core::{
        dataset::is_identity,
        namespace::term,
        page::website_placement,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};

/// The place that a project gives a page: that of one of its placements, and
/// the position of the page's fragment in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ProjectPlace {
    pub(super) order:    u32,
    pub(super) position: usize,
}

/// The pages of one target that both the project and GraphArch place.
#[derive(Default)]
pub(super) struct PlacedPages {
    /// The place of GraphArch's placement of such a page.
    // bounded: the pages of one publication.
    places: HashMap<NamedNode, ProjectPlace>,
    /// The fragments that the project places and such a page has.
    // bounded: PUBLICATION_ENTRIES for each placement of the project.
    fragments: HashSet<NamedNode>,
}

impl PlacedPages {
    /// Read them from `placements`, each with its order.
    pub(super) async fn read(
        selection: &Selection<'_>,
        target: &NamedNode,
        placements: &[(u32, NamedNode)],
    ) -> Result<Self> {
        let view = selection.view;
        // bounded: the pages of one publication.
        let made: HashSet<&NamedNode> = placements
            .iter()
            .map(|(_, placement)| placement)
            .filter(|placement| is_identity(placement))
            .collect();
        let mut pages = Self::default();
        if made.is_empty() {
            return Ok(pages);
        }
        for (order, placement) in placements {
            if is_identity(placement) {
                continue;
            }
            let component = view.node(placement, "component").await?;
            let mut fragments =
                numbered_fragments(selection, &component).await?;
            fragments.sort();
            for (position, (_, fragment)) in fragments.into_iter().enumerate() {
                let mut owners = view.objects(&fragment, "partOf").await?;
                while let Some(row) = owners.next().await? {
                    let Term::NamedNode(page) = &row["value"] else {
                        bail!("{fragment} must be part of a page with an IRI")
                    };
                    let page = website_placement(target, page);
                    if !made.contains(&page) {
                        continue;
                    }
                    pages.fragments.insert(fragment.clone());
                    if Self::in_chapter(view, &page).await? {
                        continue;
                    }
                    let place = ProjectPlace { order: *order, position };
                    pages
                        .places
                        .entry(page)
                        .and_modify(|first| *first = place.min(*first))
                        .or_insert(place);
                }
            }
        }
        Ok(pages)
    }

    /// Whether `placement` is in the chapter of a PDF, whose first page goes
    /// before the others.
    async fn in_chapter(
        view: &RevisionView,
        placement: &NamedNode,
    ) -> Result<bool> {
        if view.optional(placement, "parentPlacement").await?.is_some() {
            return Ok(true);
        }
        let child = view.pattern(
            &format!("?child {} {placement}", term("parentPlacement")),
            0,
        );
        let mut rows = view
            .dataset()
            .select(format!(
                "SELECT ?child WHERE {{ {child} }} LIMIT 1"
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }

    /// The place that the project gives the page of `placement`.
    pub(super) fn place(&self, placement: &NamedNode) -> Option<ProjectPlace> {
        self.places.get(placement).copied()
    }

    /// Whether `fragment`, which the project places, is already on its page.
    pub(super) fn has(&self, fragment: &NamedNode) -> bool {
        self.fragments.contains(fragment)
    }
}
