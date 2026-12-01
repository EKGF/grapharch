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
    /// A secondary description, such as a file's full path, shown as a
    /// tooltip.
    pub(super) hint:    Option<&'a str>,
}

impl SidebarLink<'_> {
    fn anchor(&self, prefix: &str) -> String {
        format!(
            "<a href=\"{prefix}{}\"{}{}>{}</a>",
            esc(self.route),
            if self.current {
                " aria-current=\"page\""
            } else {
                ""
            },
            self.hint
                .map(|hint| format!(" title=\"{}\"", esc(hint)))
                .unwrap_or_default(),
            label(self.label)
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

/// A label that may wrap only after `/` or `-`, never inside a word.
pub(super) fn label(text: &str) -> String {
    esc(text).replace('/', "/<wbr>").replace('-', "-<wbr>")
}

/// One titled group: the heading every sidebar uses, over its tree.
pub(super) fn group(heading: &str, label: &str, items: &str) -> String {
    format!(
        "<p class=\"repository-eyebrow\">{heading}</p><nav \
         aria-label=\"{}\">{}</nav>",
        esc(label),
        list(items)
    )
}
