//! Use Case Collector Suite: the RDF, Markdown and SPARQL files of a
//! repository's use cases, collected as one dataset with one distribution
//! per file, and the use cases authored as Markdown pages with frontmatter.
pub mod authored;
mod binding;
mod companion;
mod distribution;
mod facts;
mod scan;
mod sources;
mod vocabulary;

pub use sources::{UseCaseSources, companion};
