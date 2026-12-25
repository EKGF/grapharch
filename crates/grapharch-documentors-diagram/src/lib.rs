//! Diagram Documentor Suite: Fletcher, PlantUML and Mermaid fragments.

pub mod fletcher;
pub(crate) mod mermaid;
pub mod plantuml;

pub use {
    fletcher::FletcherDocumentor,
    mermaid::MermaidDocumentor,
    plantuml::PlantUmlDocumentor,
};
