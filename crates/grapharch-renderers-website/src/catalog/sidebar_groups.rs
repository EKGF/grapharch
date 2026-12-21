//! The Documentation sidebar of the repository layout: top-level pages
//! without children form one untitled list, and every top-level page with
//! children (a folder with an index page, a MkDocs nav section, an mdBook
//! part) is a titled group. A flat set of pages has no heading at all.
use {
    super::Catalog,
    crate::sidebar_tree::{GroupPlace, SidebarLink, group, list},
    anyhow::Result,
    oxrdf::NamedNode,
    std::collections::HashSet,
};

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
        let mut loose = String::new();
        let mut groups = String::new();
        for page in self.ordered(None) {
            if self.ordered(Some(&page.id)).is_empty() {
                loose.push_str(
                    &SidebarLink {
                        id:      page.id.as_str(),
                        route:   &page.route,
                        label:   &page.navigation_label,
                        current: (&page.id == active).into(),
                        hint:    None,
                        note:    None,
                    }
                    .leaf(prefix),
                );
                continue;
            }
            let heading = SidebarLink {
                id:      page.id.as_str(),
                route:   &page.route,
                label:   &page.navigation_label,
                current: (&page.id == active).into(),
                hint:    None,
                note:    None,
            }
            .anchor(prefix);
            let items =
                self.nav_items(Some(&page.id), active, prefix, &ancestors);
            groups.push_str(&group(
                page.id.as_str(),
                GroupPlace::after(&groups),
                &heading,
                &page.navigation_label,
                &items,
            ));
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
