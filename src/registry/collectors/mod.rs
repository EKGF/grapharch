//! Collector registry: builds the collectors that project definitions
//! configure, mapping each collector kind to its suite, over
//! a local directory or over a pinned Git content tree.

pub mod configured;
pub mod discovered;
pub(crate) mod graph_source;
pub(crate) mod loose_code;
pub mod pinned;
