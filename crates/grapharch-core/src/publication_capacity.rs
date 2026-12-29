//! What one publication may hold, as one value, so that what a build does
//! beyond a limit can be tested without generating that much content.
use crate::{
    family_limits::{
        ARTIFACT_BYTES,
        LINK_INDEX_ENTRIES,
        PDF_SOURCE_BYTES,
        PUBLICATION_CONTENT_BYTES,
        PUBLICATION_ENTRIES,
    },
    limits::WEBSITE_MAX_PAGES,
};

/// The limits of one publication that large RDF files reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicationCapacity {
    /// The Markdown of all pages, in bytes.
    pub content_bytes:     usize,
    /// The fragments of all pages.
    pub entries:           usize,
    /// The pages of things, when the rest of the website leaves room for them.
    pub thing_pages:       usize,
    /// The subjects of RDF files that links lead to.
    pub links:             usize,
    /// The references whose decision is kept from collection to rendering.
    pub references:        usize,
    /// The search index, in bytes.
    pub search_bytes:      usize,
    /// The text of the pages whose search index is that text, in bytes. The
    /// index of more text has its words.
    pub search_text_bytes: usize,
    /// The Typst source of one PDF, in bytes.
    pub typst_bytes:       u64,
    /// One PDF, in bytes.
    pub pdf_bytes:         u64,
}

impl Default for PublicationCapacity {
    fn default() -> Self {
        Self {
            content_bytes:     PUBLICATION_CONTENT_BYTES as usize,
            entries:           PUBLICATION_ENTRIES as usize,
            thing_pages:       WEBSITE_MAX_PAGES,
            // The website's link index also holds the subject of every other
            // fragment.
            links:             LINK_INDEX_ENTRIES / 4 * 3,
            references:        LINK_INDEX_ENTRIES,
            search_bytes:      32 * 1024 * 1024,
            search_text_bytes: 4 * 1024 * 1024,
            typst_bytes:       PDF_SOURCE_BYTES,
            pdf_bytes:         ARTIFACT_BYTES,
        }
    }
}
