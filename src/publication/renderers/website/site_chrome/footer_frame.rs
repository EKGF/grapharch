//! The one website footer frame: declared or generated columns, the notes
//! row, then the GraphArch credit as the footer's last line. Every footer of
//! every theme renders through this frame; no declaration removes the credit.
use crate::publication::renderers::engine::credit;

pub(in crate::publication::renderers::website) struct FooterFrame<'a> {
    /// An additional class on the `<footer>` element, such as
    /// `repository-footer`.
    pub variant: Option<&'a str>,
    /// The column groups, in order.
    pub columns: &'a str,
    /// The notes row: social icons, licence badge, copyright and notes.
    pub notes:   &'a str,
}

impl FooterFrame<'_> {
    pub fn html(&self, prefix: &str) -> String {
        let variant = self
            .variant
            .map(|variant| format!(" {variant}"))
            .unwrap_or_default();
        let grid = if self.columns.is_empty() {
            String::new()
        } else {
            format!(
                "<div class=\"site-footer-grid\">{}</div>",
                self.columns
            )
        };
        format!(
            "<footer class=\"site-footer{variant}\"><div \
             class=\"site-footer-inner\">{grid}<div \
             class=\"site-footer-notes\">{notes}{credit}</div></div></footer>",
            notes = self.notes,
            credit = Self::credit(prefix)
        )
    }

    /// The GraphArch credit and the provenance link.
    fn credit(prefix: &str) -> String {
        format!(
            "<p class=\"site-footer-credit\">{} · <a \
             href=\"{prefix}provenance.html\">Provenance</a></p>",
            credit::html()
        )
    }
}
