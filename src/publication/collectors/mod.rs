//! The Collect stage: collector suites, which read sources into the dataset,
//! their shared support, and the registry that builds configured collectors.

pub mod asset;
pub mod data;
pub mod diagram;
pub mod image;
pub mod markdown;
pub(crate) mod people;
pub mod rdf;
pub(crate) mod registry;
pub(crate) mod repository;
pub mod scanner;
pub(crate) mod support;
pub mod w3c;
