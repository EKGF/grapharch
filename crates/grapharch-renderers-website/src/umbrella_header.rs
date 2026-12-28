//! The two-level header of a website inside a `ga:Umbrella`: a slim, muted
//! parent strip above the site's own bar, which carries the site title, its
//! sections and project links, and its controls. Both rows share one content
//! grid; narrow screens fold the sections and the strip into one drawer.
use {
    super::{header::Header, site_chrome::Umbrella},
    grapharch_render_engine::markup::html_escape as esc,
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
            "{strip}<div class=\"site-bar\"><div class=\"header-grid\"><div \
             class=\"umbrella-site-brand\">{site}</div><div \
             class=\"site-bar-navigation\">{tabs}{links}</div><div \
             class=\"site-links\">{search}{toggle}{pdf}{repository}</\
             div><button class=\"header-drawer-toggle\" type=\"button\" \
             aria-expanded=\"false\" aria-controls=\"site-header\" \
             aria-label=\"Open navigation\"><svg viewBox=\"0 0 24 24\" \
             aria-hidden=\"true\"><path d=\"M4 7h16M4 12h16M4 \
             17h16\"/></svg></button></div></div>",
            strip = umbrella.strip_html(prefix),
            site = header.with_family_menu(&format!(
                "<a class=\"site-title\" href=\"{home}\">{title}</a>",
                home = if prefix.is_empty() { "./" } else { prefix },
            )),
            toggle = super::theme::COLOR_TOGGLE,
            pdf = header.pdf_download(prefix),
            repository = header.repository,
        )
    }
}
