//! Repository scanner: Git repository discovery and provenance, configured
//! Git dependencies, umbrella sources, source checkouts and the HTML legal
//! preamble read from a pinned blob.

pub mod configured_git;
pub mod git;
pub(crate) mod preamble;
pub(crate) mod source_checkout;
pub(crate) mod umbrella_source;

pub use preamble::HtmlPreambleFile;
