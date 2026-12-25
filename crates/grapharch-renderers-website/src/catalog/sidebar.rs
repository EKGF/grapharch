//! The Documentation sidebar. In the repository layout, top-level pages
//! without children form one untitled list, and every top-level page with
//! children (a folder with an index page, a MkDocs nav section, an mdBook
//! part) is a titled group. The untitled list is the top level when there is
//! one: every group then starts collapsed. A flat set of pages has no heading
//! at all.
//!
//! A large website opens only the way to the current page. Its other folders
//! are links, and a long level shows the items around the current page and a
//! link to the page that lists all of them.
use {
    super::{Catalog, Page, order::Order},
    crate::{
        sidebar_limits::{Level, MAX_WHOLE_TREE},
        sidebar_tree::{Current, GroupPlace, Note, SidebarLink, group, list},
    },
    anyhow::Result,
    grapharch_render_engine::markup::html_escape as esc,
    oxrdf::NamedNode,
    std::collections::{BTreeMap, HashSet},
};

/// The heading ID of the list of the pages beneath a page.
const SECTION_PAGES: &str = "grapharch-section-pages";

/// A generated page that lists what a sidebar has no room for.
pub(crate) struct ListingPage {
    pub(crate) slug:  &'static str,
    pub(crate) title: &'static str,
}

impl ListingPage {
    pub(crate) fn route(&self) -> String { format!("{}.html", self.slug) }
}

/// The page that lists the top level of a large Documentation chapter.
pub(crate) const TOP_PAGES: ListingPage = ListingPage {
    slug:  "documentation-pages",
    title: "All documentation pages",
};

/// The pages of Documentation and their order.
#[derive(Clone, Copy)]
struct Tree<'a> {
    pages: &'a BTreeMap<String, Page>,
    order: &'a Order,
}

/// The items of one level that a sidebar shows.
struct Shown<'a> {
    pages: Vec<&'a Page>,
    cut:   Option<usize>,
}

impl<'a> Tree<'a> {
    /// Whether every page shows the whole tree.
    fn whole(self) -> bool { self.order.len() <= MAX_WHOLE_TREE }

    fn has_pages(self, page: &Page) -> bool {
        !self.order.beneath(Some(page.id.as_str())).is_empty()
    }

    fn level(self, parent: Option<&str>, open: &HashSet<String>) -> Shown<'a> {
        let all = self.order.beneath(parent);
        let level = if self.whole() {
            Level { shown: all, cut: None }
        } else {
            Level::around(all, |id| open.contains(id))
        };
        Shown {
            pages: level.shown.iter().map(|id| &self.pages[id]).collect(),
            cut:   level.cut,
        }
    }

    /// Links to all pages beneath `parent`, when sidebars show only some.
    fn listing(self, parent: Option<&str>, prefix: &str) -> Option<String> {
        self.level(parent, &HashSet::new()).cut?;
        let items: String = self
            .order
            .beneath(parent)
            .iter()
            .map(|id| &self.pages[id])
            .map(|page| {
                format!(
                    "<li><a href=\"{prefix}{}\">{}</a></li>",
                    esc(&page.route),
                    esc(&page.navigation_label)
                )
            })
            .collect();
        Some(format!(
            "<ul class=\"section-pages\">{items}</ul>"
        ))
    }
}

/// The sidebar of one page.
struct Sidebar<'a> {
    tree:   Tree<'a>,
    active: &'a NamedNode,
    /// The page and those above it.
    // bounded: the depth of one page.
    open: HashSet<String>,
    prefix: &'a str,
}

impl Sidebar<'_> {
    fn link<'p>(&self, page: &'p Page) -> SidebarLink<'p> {
        SidebarLink {
            id:      page.id.as_str(),
            route:   &page.route,
            label:   &page.navigation_label,
            current: (&page.id == self.active).into(),
            hint:    None,
            note:    self.closed(page).then(|| {
                Note {
                    kind:  None,
                    count: self
                        .tree
                        .order
                        .beneath(Some(page.id.as_str()))
                        .len(),
                }
            }),
        }
    }

    /// Whether the pages beneath `page` are only on its own sidebar.
    fn closed(&self, page: &Page) -> bool {
        !self.tree.whole() &&
            self.tree.has_pages(page) &&
            !self.open.contains(page.id.as_str())
    }

    /// The link to the page with all `count` items beneath `parent`.
    fn all(&self, parent: Option<&str>, count: usize) -> String {
        let route = parent.map_or_else(
            || TOP_PAGES.route(),
            |id| format!("{}#{SECTION_PAGES}", self.tree.pages[id].route),
        );
        SidebarLink {
            id:      &format!("{}#all", parent.unwrap_or_default()),
            route:   &route,
            label:   &format!("All {count}"),
            current: Current::Not,
            hint:    None,
            note:    None,
        }
        .leaf(self.prefix)
    }

    fn items(&self, parent: Option<&str>) -> String {
        let level = self.tree.level(parent, &self.open);
        let mut items = level
            .cut
            .map(|count| self.all(parent, count))
            .unwrap_or_default();
        for page in level.pages {
            let link = self.link(page);
            if !self.tree.has_pages(page) || self.closed(page) {
                items.push_str(&link.leaf(self.prefix));
            } else {
                items.push_str(&link.branch(
                    self.prefix,
                    self.open.contains(page.id.as_str()),
                    &self.items(Some(page.id.as_str())),
                ));
            }
        }
        items
    }

    fn grouped(&self) -> String {
        let level = self.tree.level(None, &self.open);
        // An untitled page can be ordered after a group, so what the top
        // level is must be known before the first group is rendered.
        let (untitled, titled): (Vec<_>, Vec<_>) = level
            .pages
            .into_iter()
            .partition(|page| !self.tree.has_pages(page) || self.closed(page));
        let mut loose = level
            .cut
            .map(|count| self.all(None, count))
            .unwrap_or_default();
        for page in untitled {
            loose.push_str(&self.link(page).leaf(self.prefix));
        }
        let mut place = GroupPlace::beneath(&loose);
        let mut groups = String::new();
        for page in titled {
            groups.push_str(&group(
                page.id.as_str(),
                place,
                &self.link(page).anchor(self.prefix),
                &page.navigation_label,
                &self.items(Some(page.id.as_str())),
            ));
            place = GroupPlace::Later;
        }
        if loose.is_empty() {
            return groups;
        }
        format!(
            "<nav aria-label=\"Documentation\">{}</nav>{groups}",
            list(&loose)
        )
    }
}

impl Catalog {
    fn tree(&self) -> Tree<'_> {
        Tree { pages: &self.pages, order: self.order() }
    }

    fn sidebar<'a>(
        &'a self,
        active: &'a NamedNode,
        prefix: &'a str,
    ) -> Result<Sidebar<'a>> {
        let mut open = HashSet::from([active.as_str().to_owned()]);
        open.extend(
            self.ancestors(active)?
                .iter()
                .map(|page| page.id.as_str().to_owned()),
        );
        Ok(Sidebar { tree: self.tree(), active, open, prefix })
    }

    pub(crate) fn navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        if let Some(sidebar) = self.chapters.sidebar(active.as_str(), prefix)? {
            return Ok(sidebar);
        }
        Ok(list(&self.sidebar(active, prefix)?.items(None)))
    }

    pub(crate) fn grouped_navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        if let Some(sidebar) = self.chapters.sidebar(active.as_str(), prefix)? {
            return Ok(sidebar);
        }
        Ok(self.sidebar(active, prefix)?.grouped())
    }

    /// The sidebar of a generated report, which is not a page of the tree.
    pub(crate) fn report_navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> String {
        let sidebar = Sidebar {
            tree: self.tree(),
            active,
            open: HashSet::new(),
            prefix,
        };
        list(&sidebar.items(None))
    }

    /// The list a page ends with when sidebars show only some of the pages
    /// beneath it.
    pub(crate) fn section_pages(
        &self,
        id: &NamedNode,
        prefix: &str,
    ) -> Option<String> {
        self.tree().listing(Some(id.as_str()), prefix).map(|pages| {
            format!(
                "<h2 id=\"{SECTION_PAGES}\">All pages in this \
                 section</h2>{pages}"
            )
        })
    }

    /// The body of [`TOP_PAGES`], when sidebars show only some of the top
    /// level.
    pub(crate) fn top_pages(&self, prefix: &str) -> Option<String> {
        self.tree()
            .listing(None, prefix)
            .map(|pages| format!("<h1>{}</h1>{pages}", esc(TOP_PAGES.title)))
    }
}

#[cfg(test)]
mod tests;
