//! The one sidebar tree markup every section shares: a nested list whose
//! branches are disclosure widgets, so headings, indents, the chevron gutter
//! and the current-page pill render identically in Documentation, Code and
//! Data.
use super::super::markup::html_escape as esc;

/// One link of a sidebar tree.
pub(super) struct SidebarLink<'a> {
    /// Stable identity, which keeps a branch's open state across pages.
    pub(super) id:      &'a str,
    /// Website-relative route of the page.
    pub(super) route:   &'a str,
    pub(super) label:   &'a str,
    pub(super) current: bool,
}

impl SidebarLink<'_> {
    fn anchor(&self, prefix: &str) -> String {
        format!(
            "<a href=\"{prefix}{}\"{}>{}</a>",
            esc(self.route),
            if self.current {
                " aria-current=\"page\""
            } else {
                ""
            },
            esc(self.label)
        )
    }

    /// A leaf item.
    pub(super) fn leaf(&self, prefix: &str) -> String {
        format!("<li>{}</li>", self.anchor(prefix))
    }

    /// A branch item whose children are the already rendered `items`.
    pub(super) fn branch(
        &self,
        prefix: &str,
        open: bool,
        items: &str,
    ) -> String {
        format!(
            "<li><details \
             data-id=\"{}\"{}><summary>{}</summary>{}</details></li>",
            esc(self.id),
            if open { " open" } else { "" },
            self.anchor(prefix),
            list(items)
        )
    }
}

/// A list of rendered items.
pub(super) fn list(items: &str) -> String { format!("<ul>{items}</ul>") }
