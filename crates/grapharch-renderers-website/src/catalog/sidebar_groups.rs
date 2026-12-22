//! The Documentation sidebar of the repository layout: top-level pages
//! without children form one untitled list, and every top-level page with
//! children (a folder with an index page, a MkDocs nav section, an mdBook
//! part) is a titled group. The untitled list is the top level when there is
//! one: every group then starts collapsed. A flat set of pages has no heading
//! at all.
use {
    super::{Catalog, Page},
    crate::sidebar_tree::{GroupPlace, SidebarLink, group, list},
    anyhow::Result,
    oxrdf::NamedNode,
    std::collections::HashSet,
};

impl Page {
    /// This page's item in the sidebar of the page `active`.
    fn sidebar_link(&self, active: &NamedNode) -> SidebarLink<'_> {
        SidebarLink {
            id:      self.id.as_str(),
            route:   &self.route,
            label:   &self.navigation_label,
            current: (&self.id == active).into(),
            hint:    None,
            note:    None,
        }
    }
}

impl Catalog {
    pub(crate) fn grouped_navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        if let Some(sidebar) = self.chapters.sidebar(active.as_str(), prefix)? {
            return Ok(sidebar);
        }
        let ancestors: HashSet<_> = self
            .ancestors(active)?
            .iter()
            .map(|p| p.id.clone())
            .collect();
        // An untitled page can be ordered after a group, so what the top
        // level is must be known before the first group is rendered.
        let (untitled, titled): (Vec<_>, Vec<_>) = self
            .ordered(None)
            .into_iter()
            .partition(|page| self.ordered(Some(&page.id)).is_empty());
        let loose: String = untitled
            .iter()
            .map(|page| page.sidebar_link(active).leaf(prefix))
            .collect();
        let mut place = GroupPlace::beneath(&loose);
        let mut groups = String::new();
        for page in titled {
            groups.push_str(&group(
                page.id.as_str(),
                place,
                &page.sidebar_link(active).anchor(prefix),
                &page.navigation_label,
                &self.nav_items(Some(&page.id), active, prefix, &ancestors),
            ));
            place = GroupPlace::Later;
        }
        let loose = if loose.is_empty() {
            String::new()
        } else {
            format!(
                "<nav aria-label=\"Documentation\">{}</nav>",
                list(&loose)
            )
        };
        Ok(format!("{loose}{groups}"))
    }
}
