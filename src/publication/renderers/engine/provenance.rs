//! Human-readable generation evidence, read only from the pinned source graph.
mod fields;
mod html;
mod identifiers;
mod model;
mod operator;
mod read;
mod typst;

pub(in crate::publication::renderers) use model::{ID, Provenance};
