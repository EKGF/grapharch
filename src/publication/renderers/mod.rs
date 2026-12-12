//! The Render stage: the render engine, renderer suites, and the registry
//! that hands each resolved plan to the suite that writes it.

pub(crate) mod bookshelf;
pub mod engine;
pub mod registry;
