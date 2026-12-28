//! The Markdown of one website page, assembled from its fragments.
use {
    super::catalog::Page,
    anyhow::{Result, ensure},
    grapharch_class_diagram::TextSize,
    grapharch_render_engine::content::Entry,
};

/// The text of the page being assembled. Review warnings take only the room
/// the page's own content leaves; the quality report lists them all.
#[derive(Default)]
pub(super) struct PageText {
    // bounded: PAGE_STORED_BYTES.
    text:   String,
    size:   TextSize,
    /// The warnings the page shows, in bytes.
    review: usize,
}

impl PageText {
    pub(super) fn push(&mut self, page: &Page, entry: &Entry) -> Result<()> {
        let fits =
            (page.size + (self.review + entry.review_bytes).into()).fits_page();
        let body = if fits {
            self.review += entry.review_bytes;
            &entry.body
        } else {
            entry.content()
        };
        self.text.push_str(body);
        self.size += TextSize::of(body);
        ensure!(
            self.size.fits_page(),
            "website page {} exceeds 1 MiB content budget",
            page.source
        );
        Ok(())
    }

    pub(super) fn as_str(&self) -> &str { &self.text }

    pub(super) fn clear(&mut self) {
        self.text.clear();
        self.size = TextSize::default();
        self.review = 0;
    }
}
