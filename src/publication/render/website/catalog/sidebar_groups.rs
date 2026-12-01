//! The Documentation sidebar of the repository layout: top-level pages
//! without children form one untitled list, and every top-level page with
//! children (a folder with an index page, a MkDocs nav section, an mdBook
//! part) is a titled group. A flat set of pages has no heading at all.
use {
    super::Catalog,
    crate::publication::render::website::sidebar_tree::{
        SidebarLink,
        group,
        label,
        list,
    },
    anyhow::Result,
    oxrdf::NamedNode,
    std::collections::HashSet,
};

impl Catalog {
    pub(in crate::publication::render::website) fn grouped_navigation(
        &self,
        active: &NamedNode,
        prefix: &str,
    ) -> Result<String> {
        if let Some(sidebar) = self.sections.sidebar(active.as_str(), prefix)? {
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
                        current: &page.id == active,
                        hint:    None,
                    }
                    .leaf(prefix),
                );
                continue;
            }
            let heading = format!(
                "<a href=\"{prefix}{}\"{}>{}</a>",
                crate::publication::render::markup::html_escape(&page.route),
                if &page.id == active {
                    " aria-current=\"page\""
                } else {
                    ""
                },
                label(&page.navigation_label)
            );
            let items =
                self.nav_items(Some(&page.id), active, prefix, &ancestors);
            groups.push_str(&group(&heading, &page.navigation_label, &items));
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
