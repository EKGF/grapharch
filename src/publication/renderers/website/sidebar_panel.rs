//! One left rail shell; only its intentional mobile/sticky layout varies.
use crate::publication::renderers::engine::{
    markup::html_escape as esc,
    model::Plan,
};

pub(super) enum Layout {
    Standard { sections: bool },
    Repository,
}

pub(super) fn render(
    plan: &Plan,
    content: &str,
    layout: Layout,
    resize: &str,
) -> String {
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
