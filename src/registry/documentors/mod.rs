//! Documentor registry: the documentors GraphArch runs for every project,
//! and the documentor uses a project configures.

mod configured;
mod project;

pub use {
    configured::DocumentorUse,
    project::{ProjectDocumentor, ProjectDocumentors},
};
