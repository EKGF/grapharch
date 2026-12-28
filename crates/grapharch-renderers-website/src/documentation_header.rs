//! The header of a documentation identity skin: the brand logo, the centred
//! site title and the identity marks, then the primary tabs with the colour
//! scheme toggle and search. The repository is linked from the footer.
use {
    super::header::Header,
    grapharch_render_engine::markup::html_escape as esc,
};

pub(super) struct DocumentationHeader<'a> {
    pub header: &'a Header,
    pub prefix: &'a str,
    /// The primary navigation's tabs, empty when the profile omits them.
    pub tabs:   &'a str,
}

impl DocumentationHeader<'_> {
    pub(super) fn html(&self) -> String {
        let Self { header, prefix, tabs } = self;
        let search = if header.chrome.search() {
            super::search::button()
        } else {
            ""
        };
        format!(
            "<div class=\"documentation-identity-row\">{brand}{title}<div \
             class=\"identity-marks\">{marks}</div></div><div \
             class=\"documentation-tabs-row\">{tabs}<div \
             class=\"site-links\">{toggle}{search}{pdf}</div></div>",
            brand = header.identity.brand_html(prefix),
            title = header.with_family_menu(&format!(
                "<a class=\"site-title\" href=\"{prefix}\">{}</a>",
                esc(&header.title)
            )),
            marks = header.identity.marks_html(prefix),
            toggle = super::theme::COLOR_TOGGLE,
            pdf = header.pdf_download(prefix),
        )
    }
}
