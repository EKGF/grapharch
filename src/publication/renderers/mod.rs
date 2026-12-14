//! The Render stage: the render engine, renderer suites, and the registry
//! that hands each resolved plan to the suite that writes it.

pub(crate) mod bookshelf;
pub(crate) mod class_diagram;
pub mod engine;
pub(crate) mod html;
pub(crate) mod pdf;
pub(crate) mod rdf;
pub mod registry;
pub(crate) mod specification;
pub(crate) mod website;
