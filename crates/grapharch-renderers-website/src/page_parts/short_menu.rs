//! The short form of a large menu: the way to the current page.

/// A menu's links to the current page and to those above it, with the
/// headings over them.
pub(crate) struct ShortMenu<'a> {
    menu:   &'a str,
    prefix: &'a str,
}

/// An element of the menu that is shown only around the current page.
struct Frame {
    /// Where it starts in the short form.
    start: usize,
    kept:  bool,
}

impl<'a> ShortMenu<'a> {
    const CURRENT: &'static str = " aria-current=\"";
    const GROUP: &'static str = "<details class=\"sidebar-group\"";

    /// The short form of `menu` on a page whose path to the website root is
    /// `prefix`.
    pub(crate) fn of(menu: &'a str, prefix: &'a str) -> Self {
        Self { menu, prefix }
    }

    pub(crate) fn html(&self) -> String {
        let mut short = String::new();
        // bounded: the depth of the menu.
        let mut frames: Vec<Frame> = Vec::new();
        for piece in self.menu.split_inclusive('>') {
            let start = short.len() + piece.find('<').unwrap_or(piece.len());
            let tag = &piece[piece.find('<').unwrap_or(piece.len())..];
            short.push_str(piece);
            if tag.starts_with("<li") || tag.starts_with("<details") {
                // The row of a branch decides for the branch.
                let kept = tag.starts_with("<details") &&
                    !tag.starts_with(Self::GROUP);
                frames.push(Frame { start, kept });
            } else if tag.starts_with("<a ") && tag.contains(Self::CURRENT) {
                frames.iter_mut().for_each(|frame| frame.kept = true);
            } else if (tag == "</li>" || tag == "</details>") &&
                let Some(frame) = frames.pop() &&
                !frame.kept
            {
                short.truncate(frame.start);
            }
        }
        if short.contains("<a ") {
            return short;
        }
        // A page that the menu does not have, such as a report.
        format!(
            "<nav aria-label=\"Documentation\">{}</nav>",
            crate::sidebar_tree::list(
                &crate::sidebar_tree::SidebarItem {
                    id:      "home",
                    href:    Some(
                        if self.prefix.is_empty() {
                            "./"
                        } else {
                            self.prefix
                        }
                    ),
                    label:   "Home",
                    current: false.into(),
                    hint:    None,
                    note:    None,
                }
                .leaf()
            )
        )
    }
}
