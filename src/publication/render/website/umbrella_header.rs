//! The two-level header of a website inside a `ga:Umbrella`: a slim, muted
//! parent strip above the site's own bar, which carries the site title, its
//! sections and project links, and its controls. Both rows share one content
//! grid; narrow screens fold the sections and the strip into one drawer.
use super::{
    super::markup::html_escape as esc,
    header::Header,
    site_chrome::Umbrella,
};

pub(super) struct UmbrellaHeader<'a> {
    pub header:   &'a Header,
    pub umbrella: &'a Umbrella,
    pub prefix:   &'a str,
    /// The primary navigation's tabs, empty when the profile omits them.
    pub tabs:     &'a str,
}

impl UmbrellaHeader<'_> {
    pub(super) fn html(&self) -> String {
        let Self { header, umbrella, prefix, tabs } = self;
        let title = esc(&header.title);
        let links = header.links.html(prefix);
        let links = if links.is_empty() {
            String::new()
        } else {
            format!(
                "<nav class=\"project-links\" \
                 aria-label=\"{title}\">{links}</nav>"
            )
        };
        let search = if header.chrome.search() {
            super::search::button()
        } else {
            ""
        };
        format!(
            "{strip}<div class=\"site-bar\"><div class=\"header-grid\"><a \
             class=\"site-title\" href=\"{prefix}\">{title}</a><div \
             class=\"site-bar-navigation\">{tabs}{links}</div><div \
             class=\"site-links\">{search}{toggle}{pdf}{repository}</\
             div><button class=\"header-drawer-toggle\" type=\"button\" \
             aria-expanded=\"false\" aria-controls=\"site-header\" \
             aria-label=\"Open navigation\"><svg viewBox=\"0 0 24 24\" \
             aria-hidden=\"true\"><path d=\"M4 7h16M4 12h16M4 \
             17h16\"/></svg></button></div></div>",
            strip = umbrella.strip_html(prefix),
            toggle = super::theme::COLOR_TOGGLE,
            pdf = header.pdf_download(prefix),
            repository = header.repository,
        )
    }
}

impl UmbrellaHeader<'_> {
    /// The separator that resizes the rail, placed inside the sidebar.
    pub(super) const RAIL_HANDLE: &'static str =
        "<div id=\"sidebar-resize\" class=\"sidebar-resize\" \
         role=\"separator\" tabindex=\"0\" aria-label=\"Resize sidebar\" \
         aria-orientation=\"vertical\" aria-valuemin=\"180\" \
         aria-valuemax=\"560\" aria-valuenow=\"240\" title=\"Drag to resize. \
         Arrow keys adjust the width; Enter resets it.\"></div>";
    /// Applies a saved rail width before first paint, clamped as the resizer
    /// clamps it, so that no column edge moves once the page shows.
    pub(super) const RAIL_PREPAINT: &'static str =
        "<script data-sidebar-prepaint>(()=>{let \
         w;try{w=Number(localStorage.getItem('grapharch:sidebar-width'\
         ))}catch{return}if(!(w>=180&&w<=560))return;w=Math.min(w,Math.\
         min(560,Math.max(180,Math.floor(innerWidth*.38))));document.\
         documentElement.style.setProperty('--sidebar-width-preference',w+'px'\
         )})()</script>";
    /// The custom property the page grid derives its rail width from; the
    /// sidebar resizer sets it on the document root.
    pub(super) const RAIL_PROPERTY: &'static str = "--sidebar-width-preference";
}
