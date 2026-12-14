//! What a catalog tells about its pages as a whole.
use super::Catalog;

impl Catalog {
    /// The number of pages the catalog lays out.
    pub fn page_count(&self) -> usize { self.pages.len() }

    /// Whether every page carries a heading with this anchor.
    pub fn every_page_has_heading(&self, anchor: &str) -> bool {
        self.pages
            .values()
            .all(|page| page.headings.contains(anchor))
    }
}
