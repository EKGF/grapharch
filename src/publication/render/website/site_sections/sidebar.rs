//! A section's sidebar: each subsection with pages is a top-level branch,
//! headed by its index page, over the subsection's page tree. It renders
//! through the shared sidebar tree, as the Documentation sidebar does.
use {
    super::SiteSections,
    crate::publication::render::{
        markup::html_escape as esc,
        website::sidebar_tree::{SidebarLink, group},
    },
    anyhow::{Result, ensure},
    std::collections::BTreeSet,
};

/// Deepest page tree a subsection may nest.
const MAX_DEPTH: usize = 64;

impl SiteSections {
    /// The sidebar of a page outside Documentation, or `None` for a
    /// Documentation page.
    pub(in crate::publication::render::website) fn sidebar(
        &self,
        active: &str,
        prefix: &str,
    ) -> Result<Option<String>> {
        let Some(section) = self.section(active) else {
            return Ok(None)
        };
        let mut ancestors = BTreeSet::new(); // bounded: MAX_DEPTH + 2 pages.
        let mut cursor = Some(active);
        while let Some(id) = cursor {
            ensure!(
                ancestors.len() <= MAX_DEPTH + 1 && ancestors.insert(id),
                "cycle or excessive section navigation depth at {id}"
            );
            cursor = self.pages.get(id).and_then(|p| p.parent.as_deref());
        }
        let mut groups = String::new();
        for subsection in self.catalogue.subsections_of(section) {
            let Some((index, page)) = self.pages.iter().find(|(_, page)| {
                page.membership.index &&
                    page.membership.subsection.as_ref() ==
                        Some(&subsection.iri)
            }) else {
                continue
            };
            let mut items = String::new();
            for child in self.children.get(index).into_iter().flatten() {
                items.push_str(
                    &self.item(child, active, prefix, &ancestors, 0)?,
                );
            }
            // The subsection is the heading, linked to its index page; its
            // pages are the first level beneath it.
            let heading = format!(
                "<a href=\"{prefix}{}\"{}>{}</a>",
                esc(&page.route),
                if index == active {
                    " aria-current=\"page\""
                } else {
                    ""
                },
                esc(&subsection.label)
            );
            groups.push_str(&group(&heading, &subsection.label, &items));
        }
        Ok(Some(format!(
            "<div class=\"section-sidebar\" data-section=\"{}\">{groups}</div>",
            esc(section.as_str())
        )))
    }

    fn item(
        &self,
        id: &str,
        active: &str,
        prefix: &str,
        ancestors: &BTreeSet<&str>,
        depth: usize,
    ) -> Result<String> {
        ensure!(
            depth <= MAX_DEPTH,
            "section navigation depth exceeded"
        );
        let page = &self.pages[id];
        let link = SidebarLink {
            id,
            route: &page.route,
            label: &page.title,
            current: id == active,
            hint: page.hint.as_deref(),
        };
        let Some(children) = self.children.get(id) else {
            return Ok(link.leaf(prefix))
        };
        let mut nested = String::new();
        for child in children {
            nested.push_str(&self.item(
                child,
                active,
                prefix,
                ancestors,
                depth + 1,
            )?);
        }
        Ok(link.branch(prefix, ancestors.contains(id), &nested))
    }
}
