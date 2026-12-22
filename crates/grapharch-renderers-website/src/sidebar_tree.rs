//! The one sidebar tree markup every section shares: a nested list whose
//! branches are disclosure widgets, so headings, indents, the chevron gutter
//! and the current-page pill render identically in Documentation, Code and
//! Data.
use grapharch_render_engine::markup::html_escape as esc;

/// How a sidebar item relates to the page that shows the sidebar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Current {
    Not,
    /// The item is the page.
    Page,
    /// The page has no item of its own; this is the nearest one above it.
    Within,
}

impl From<bool> for Current {
    fn from(page: bool) -> Self { if page { Self::Page } else { Self::Not } }
}

impl Current {
    fn attribute(self) -> &'static str {
        match self {
            Self::Not => "",
            Self::Page => " aria-current=\"page\"",
            Self::Within => " aria-current=\"true\"",
        }
    }
}

/// What a sidebar item says after its label: the kind of thing it is, and
/// how many items are directly beneath it.
#[derive(Clone, Copy)]
pub(super) struct Note<'a> {
    pub(super) kind:  Option<&'a str>,
    pub(super) count: usize,
}

impl Note<'_> {
    fn html(self) -> String {
        let count = (self.count > 0).then(|| {
            format!(
                "<span title=\"{0} directly beneath\">{0}</span>",
                self.count
            )
        });
        let parts: Vec<String> =
            self.kind.map(esc).into_iter().chain(count).collect(); // bounded: two.
        if parts.is_empty() {
            return String::new();
        }
        format!(
            " <span class=\"sidebar-note\">{}</span>",
            parts.join(" · ")
        )
    }
}

/// One link of a sidebar tree.
pub(super) struct SidebarLink<'a> {
    /// Stable identity, which keeps a branch's open state across pages.
    pub(super) id:      &'a str,
    /// Website-relative route of the page.
    pub(super) route:   &'a str,
    pub(super) label:   &'a str,
    pub(super) current: Current,
    /// A secondary description, such as a file's full path, shown as a
    /// tooltip.
    pub(super) hint:    Option<&'a str>,
    pub(super) note:    Option<Note<'a>>,
}

/// A resolved presentation item, independent of its authored/generated model.
pub(super) struct SidebarItem<'a> {
    pub(super) id:      &'a str,
    pub(super) href:    Option<&'a str>,
    pub(super) label:   &'a str,
    pub(super) current: Current,
    pub(super) hint:    Option<&'a str>,
    pub(super) note:    Option<Note<'a>>,
}

impl SidebarLink<'_> {
    fn item<'a>(&'a self, href: &'a str) -> SidebarItem<'a> {
        SidebarItem {
            id:      self.id,
            href:    Some(href),
            label:   self.label,
            current: self.current,
            hint:    self.hint,
            note:    self.note,
        }
    }

    pub(super) fn anchor(&self, prefix: &str) -> String {
        self.item(&format!("{prefix}{}", self.route)).anchor()
    }

    pub(super) fn leaf(&self, prefix: &str) -> String {
        self.item(&format!("{prefix}{}", self.route)).leaf()
    }

    pub(super) fn branch(
        &self,
        prefix: &str,
        open: bool,
        items: &str,
    ) -> String {
        self.item(&format!("{prefix}{}", self.route))
            .branch(open, items)
    }
}

impl SidebarItem<'_> {
    pub(super) fn anchor(&self) -> String {
        let Some(href) = self.href else {
            return format!(
                "<span class=\"sidebar-label\">{}</span>",
                label(self.label)
            );
        };
        format!(
            "<a class=\"sidebar-link\" href=\"{}\"{}{}>{}{}</a>",
            esc(href),
            self.current.attribute(),
            self.hint
                .map(|hint| format!(" title=\"{}\"", esc(hint)))
                .unwrap_or_default(),
            label(self.label),
            self.note.map(Note::html).unwrap_or_default()
        )
    }

    /// A leaf item.
    pub(super) fn leaf(&self) -> String {
        format!(
            "<li class=\"sidebar-item\">{}</li>",
            self.anchor()
        )
    }

    /// A branch item whose children are the already rendered `items`.
    pub(super) fn branch(&self, open: bool, items: &str) -> String {
        format!(
            "<li class=\"sidebar-item\"><details \
             data-id=\"{}\"{}><summary>{}</summary><ul \
             class=\"sidebar-children\">{items}</ul></details></li>",
            esc(self.id),
            if open { " open" } else { "" },
            self.anchor(),
        )
    }
}

/// A list of rendered items.
pub(super) fn list(items: &str) -> String {
    format!("<ul class=\"sidebar-tree\">{items}</ul>")
}

/// A label that may wrap only after `/` or `-`, never inside a word.
pub(super) fn label(text: &str) -> String {
    esc(text).replace('/', "/<wbr>").replace('-', "-<wbr>")
}

/// Where a titled group stands in its sidebar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GroupPlace {
    /// The top level of the sidebar: its first group, with no untitled
    /// items above it.
    First,
    Later,
}

impl GroupPlace {
    /// The place of the group that follows `rendered`, the untitled items
    /// and groups above it.
    pub(super) fn beneath(rendered: &str) -> Self {
        if rendered.is_empty() {
            Self::First
        } else {
            Self::Later
        }
    }
}

/// One titled group: the heading every sidebar uses, over its tree. The
/// group is a branch like the others, with its state kept by `id`. It starts
/// collapsed, except the top-level group and the group of the current page, so
/// that no reader lands on a page whose entry is hidden.
pub(super) fn group(
    id: &str,
    place: GroupPlace,
    heading: &str,
    label: &str,
    items: &str,
) -> String {
    let current = |html: &str| html.contains(" aria-current=\"");
    let open = place == GroupPlace::First || current(heading) || current(items);
    format!(
        "<details class=\"sidebar-group\" data-id=\"{}\"{}><summary \
         class=\"sidebar-heading\">{heading}</summary><nav \
         aria-label=\"{}\">{}</nav></details>",
        esc(id),
        if open { " open" } else { "" },
        esc(label),
        list(items)
    )
}

/// The same first-row heading and line box for every sidebar model.
pub(super) fn heading(content: &str) -> String {
    format!("<p class=\"sidebar-heading\">{content}</p>")
}
