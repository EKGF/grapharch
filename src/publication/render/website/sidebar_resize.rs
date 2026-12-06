//! Shared markup and prepaint for resizable companion sidebars.

/// The separator that resizes the rail, placed inside the sidebar.
pub(super) const HANDLE: &str =
    "<div id=\"sidebar-resize\" class=\"sidebar-resize\" role=\"separator\" \
     tabindex=\"0\" aria-label=\"Resize sidebar\" \
     aria-orientation=\"vertical\" aria-valuemin=\"180\" \
     aria-valuemax=\"560\" aria-valuenow=\"240\" title=\"Drag to resize. \
     Arrow keys adjust the width; Enter resets it.\"></div>";
/// Applies a saved rail width before first paint, clamped as the resizer
/// clamps it, so that no column edge moves once the page shows.
pub(super) const PREPAINT: &str = concat!(
    "<script data-sidebar-prepaint>",
    include_str!("sidebar-prepaint.js"),
    "</script>"
);
/// The custom property the page grid derives its rail width from; the
/// sidebar resizer sets it on the document root.
pub(super) const PROPERTY: &str = "--sidebar-width-preference";
