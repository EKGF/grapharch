//! What a build publishes, decided before it renders: every output with its
//! kind, its address and the reason it is published.
mod paired_pdf;
mod plan;
mod planned;
mod published;
mod record;
mod website;

pub use {
    paired_pdf::PairedPdf,
    plan::OutputPlan,
    planned::{OutputOrigin, PlannedOutput},
    published::PublishedTarget,
    website::companion_pdf,
};
