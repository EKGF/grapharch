//! A chapter's sidebar: each section with pages is a top-level branch,
//! headed by its index page, over the section's page tree. It renders
//! through the shared sidebar tree, as the Documentation sidebar does.
use {
    super::Chapters,
    crate::sidebar_tree::{Current, GroupPlace, Note, SidebarLink, group},
    anyhow::{Result, ensure},
    grapharch_render_engine::markup::html_escape as esc,
    std::collections::BTreeSet,
};

/// Deepest page tree a section may nest.
const MAX_DEPTH: usize = 64;

/// Most pages of one section whose whole tree every page shows. Every page
/// repeats its sidebar, so a larger tree opens only around the current page;
/// its other branches are links to their own pages.
const MAX_WHOLE_TREE: usize = 512;

/// How the pages of one section are listed.
#[derive(Clone, Copy)]
struct Tree {
    /// Every branch is written out.
    whole: bool,
    /// The pages are of different kinds, so each says which.
    kinds: bool,
}

/// The page a sidebar is shown on.
struct Position<'a> {
    active:    &'a str,
    /// The page itself, or the nearest page above it that is listed.
    // bounded: one page.
    shown: &'a str,
    // bounded: MAX_DEPTH + 2 pages.
    ancestors: BTreeSet<&'a str>,
}

impl Position<'_> {
    fn current(&self, id: &str) -> Current {
        if id == self.active {
            Current::Page
        } else if id == self.shown {
            Current::Within
        } else {
            Current::Not
        }
    }
}

impl Chapters {
    /// The sidebar of a page outside Documentation, or `None` for a
    /// Documentation page.
    pub(crate) fn sidebar(
        &self,
        active: &str,
        prefix: &str,
    ) -> Result<Option<String>> {
        let Some(chapter) = self.chapter(active) else {
            return Ok(None)
        };
        self.sidebar_of(chapter, active, prefix).map(Some)
    }

    /// The sidebar of `chapter`, with `active` current when it is one of
    /// the chapter's pages.
    pub(crate) fn sidebar_of(
        &self,
        chapter: &grapharch_core::chapter::ChapterIri,
        active: &str,
        prefix: &str,
    ) -> Result<String> {
        let mut ancestors = BTreeSet::new(); // bounded: MAX_DEPTH + 2 pages.
        let mut cursor = Some(active);
        while let Some(id) = cursor {
            ensure!(
                ancestors.len() <= MAX_DEPTH + 1 && ancestors.insert(id),
                "cycle or excessive chapter navigation depth at {id}"
            );
            cursor = self.pages.get(id).and_then(|p| p.parent.as_deref());
        }
        let mut shown = active;
        while let Some(page) = self.pages.get(shown) &&
            !page.membership.listed &&
            !page.membership.index &&
            let Some(parent) = page.parent.as_deref()
        {
            shown = parent;
        }
        let position = Position { active, shown, ancestors };
        let mut groups = String::new();
        for section in self.catalogue.sections_of(chapter) {
            let Some((index, page)) = self.pages.iter().find(|(_, page)| {
                page.membership.index &&
                    page.membership.section.as_ref() == Some(&section.iri)
            }) else {
                continue
            };
            let mut listed = 0;
            let mut badges = BTreeSet::new(); // bounded: two kinds.
            for page in self.pages.values().filter(|page| {
                page.membership.listed &&
                    page.membership.section.as_ref() == Some(&section.iri)
            }) {
                listed += 1;
                if badges.len() < 2 {
                    badges.insert(page.badge.as_deref());
                }
            }
            let tree = Tree {
                whole: listed <= MAX_WHOLE_TREE,
                kinds: badges.len() > 1,
            };
            let mut items = String::new();
            for child in self.children.get(index).into_iter().flatten() {
                items.push_str(&self.item(child, &position, prefix, tree, 0)?);
            }
            // The section is the heading, linked to its index page; its
            // pages are the first level beneath it.
            let heading = SidebarLink {
                id:      index,
                route:   &page.route,
                label:   &section.label,
                current: position.current(index),
                hint:    None,
                note:    None,
            }
            .anchor(prefix);
            groups.push_str(&group(
                index,
                GroupPlace::beneath(&groups),
                &heading,
                &section.label,
                &items,
            ));
        }
        Ok(format!(
            "<div class=\"section-sidebar\" data-section=\"{}\">{groups}</div>",
            esc(chapter.as_str())
        ))
    }

    fn item(
        &self,
        id: &str,
        position: &Position<'_>,
        prefix: &str,
        tree: Tree,
        depth: usize,
    ) -> Result<String> {
        ensure!(
            depth <= MAX_DEPTH,
            "chapter navigation depth exceeded"
        );
        let page = &self.pages[id];
        let link = SidebarLink {
            id,
            route: &page.route,
            label: &page.title,
            current: position.current(id),
            hint: page.hint.as_deref(),
            note: page.railed.then(|| {
                Note {
                    kind:  page.badge.as_deref().filter(|_| tree.kinds),
                    count: self.children.get(id).map_or(0, Vec::len),
                }
            }),
        };
        let open = position.ancestors.contains(id);
        let Some(children) =
            self.children.get(id).filter(|_| tree.whole || open)
        else {
            return Ok(link.leaf(prefix))
        };
        let mut nested = String::new();
        for child in children {
            nested.push_str(&self.item(
                child,
                position,
                prefix,
                tree,
                depth + 1,
            )?);
        }
        Ok(link.branch(prefix, open, &nested))
    }
}
