//! One left rail shell; only its intentional mobile/sticky layout varies.
use {
    super::{
        integrated_outline::IntegratedOutline,
        page_parts::{PartsOfPage, ShortMenu},
    },
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
};

pub(super) enum Layout {
    Standard { sections: bool },
    Repository,
}

/// What the rail shows, from top to bottom.
pub(super) struct Contents<'a> {
    pub(super) title:   &'a str,
    /// The menu, which the pages of a website have in common.
    pub(super) menu:    &'a str,
    /// The page's own outline, in the menu.
    pub(super) outline: Option<&'a IntegratedOutline<'a>>,
    pub(super) end:     &'a str,
}

impl Contents<'_> {
    fn html(&self, parts: &mut PartsOfPage<'_>) -> String {
        let menu = parts
            .place(self.menu, |prefix| {
                ShortMenu::of(self.menu, prefix).html()
            })
            .with(|menu| {
                match self.outline {
                    Some(outline) => outline.place(&menu),
                    None => menu,
                }
            })
            .html();
        format!("{}{menu}{}", self.title, self.end)
    }
}

pub(super) fn render(
    plan: &Plan,
    contents: &Contents<'_>,
    layout: Layout,
    resize: &str,
    parts: &mut PartsOfPage<'_>,
) -> String {
    let content = contents.html(parts);
    let (class, content) = match layout {
        Layout::Standard { sections } => {
            (
                if sections {
                    "site-navigation sidebar-sections"
                } else {
                    "site-navigation"
                },
                format!(
                    "<details class=\"sidebar-content\" open><summary>Browse \
                     documentation</summary>{content}</details>"
                ),
            )
        },
        Layout::Repository => {
            (
                "site-navigation repository-sidebar",
                format!(
                    "<div class=\"repository-sidebar-content \
                     sidebar-content\">{content}</div>"
                ),
            )
        },
    };
    format!(
        "<aside class=\"{class}\" data-project=\"{}\" \
         data-target=\"{}\">{content}{resize}</aside>",
        esc(plan.project.as_str()),
        esc(plan.target.as_str())
    )
}
