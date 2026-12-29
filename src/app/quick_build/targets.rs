//! The publication targets a `ga:Project` declares: reading them, checking
//! where each belongs, choosing the ones a build publishes, and collecting
//! them with the website and ontology-family pipelines.
mod build;
mod declared;
mod layout;
mod misplaced;
mod selection;

pub use selection::TargetSelector;
pub(super) use {
    build::{CollectedTargets, FailedTarget, TargetBuild, TargetOptions},
    declared::{DeclaredTarget, DeclaredTargets},
};
