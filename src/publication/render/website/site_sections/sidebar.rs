//! A section's sidebar: one group per subsection with pages, each headed by
//! its index page and listing the subsection's pages as a tree.
use {
    super::SiteSections,
    crate::publication::render::markup::html_escape as esc,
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
            let mut entries = String::new();
            for child in self.children.get(index).into_iter().flatten() {
                entries.push_str(
                    &self.entry(child, active, prefix, &ancestors, 0)?,
                );
            }
            groups.push_str(&format!(
                "<p class=\"sidebar-section-title\">{}</p>{}",
                self.link(
                    index,
                    &page.route,
                    &subsection.label,
                    active,
                    prefix
                ),
                if entries.is_empty() {
                    String::new()
                } else {
                    format!("<ul>{entries}</ul>")
                }
            ));
        }
        let label = &self
            .catalogue
            .section(section)
            .expect("placed sections are declared")
            .label;
        Ok(Some(format!(
            "<nav class=\"section-navigation\" data-section=\"{}\" \
             aria-label=\"{}\">{groups}</nav>",
            esc(section.as_str()),
            esc(label)
        )))
    }

    fn link(
        &self,
        id: &str,
        route: &str,
        label: &str,
        active: &str,
        prefix: &str,
    ) -> String {
        format!(
            "<a href=\"{prefix}{}\"{}>{}</a>",
            esc(route),
            if id == active {
                " aria-current=\"page\""
            } else {
                ""
            },
            esc(label)
        )
    }

    fn entry(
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
        let link = self.link(id, &page.route, &page.title, active, prefix);
        let Some(children) = self.children.get(id) else {
            return Ok(format!("<li>{link}</li>"))
        };
        let mut nested = String::new();
        for child in children {
            nested.push_str(&self.entry(
                child,
                active,
                prefix,
                ancestors,
                depth + 1,
            )?);
        }
        Ok(format!(
            "<li><details \
             data-id=\"{}\"{}><summary>{link}</summary><ul>{nested}</ul></\
             details></li>",
            esc(id),
            if ancestors.contains(id) { " open" } else { "" }
        ))
    }
}
