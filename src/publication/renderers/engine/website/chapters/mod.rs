//! Chapters: header tabs, landing links and per-section sidebars,
//! from the RDF chapter facts of the selected pages.
mod placement;
mod shortcut;
mod sidebar;
mod tabs;

pub(super) use {
    placement::Chapters,
    tabs::{ActiveChapter, TabSet},
};
