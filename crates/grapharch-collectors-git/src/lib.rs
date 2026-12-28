//! Git Collector Suite: Git repository discovery and provenance, configured
//! Git dependencies, source checkouts and the HTML legal
//! preamble read from a pinned blob.

pub mod checkouts;
pub mod git;
pub(crate) mod preamble;
pub mod source_checkout;

pub use preamble::HtmlPreambleFile;
