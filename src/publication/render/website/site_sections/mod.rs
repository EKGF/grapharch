//! Website sections: header tabs, landing links and per-section sidebars,
//! from the RDF section facts of the selected pages.
mod placement;
mod shortcut;
mod sidebar;
mod tabs;

pub(super) use {
    placement::SiteSections,
    tabs::{ActiveSection, TabSet},
};
