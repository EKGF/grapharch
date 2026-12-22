//! The Markdown of one website page, assembled from its fragments.
use {
    super::catalog::Page,
    anyhow::{Result, ensure},
    grapharch_core::limits::PAGE_CONTENT_BYTES,
    grapharch_render_engine::content::Entry,
};

/// The text of the page being assembled. Review warnings take only the room
/// the page's own content leaves; the quality report lists them all.
#[derive(Default)]
pub(super) struct PageText {
    // bounded: PAGE_CONTENT_BYTES.
    text:   String,
    /// The warnings the page shows, in bytes.
    review: usize,
}

impl PageText {
    pub(super) fn push(&mut self, page: &Page, entry: &Entry) -> Result<()> {
        let fits =
            page.bytes + self.review + entry.review_bytes <= PAGE_CONTENT_BYTES;
        if fits {
            self.review += entry.review_bytes;
            self.text.push_str(&entry.body);
        } else {
            self.text.push_str(entry.content());
        }
        ensure!(
            self.text.len() <= PAGE_CONTENT_BYTES,
            "website page {} exceeds 1 MiB content budget",
            page.source
        );
        Ok(())
    }

    pub(super) fn as_str(&self) -> &str { &self.text }

    pub(super) fn clear(&mut self) {
        self.text.clear();
        self.review = 0;
    }
}
