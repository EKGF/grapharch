//! The full run: everything that follows from the RDF that a project's
//! sources state, by all rules of OWL 2 RL, and everything that is wrong
//! with it, by the same rules and by the SHACL shapes among the sources.
//!
//! All sources together are one graph here, because an ontology in one file
//! and the data in another belong together. The derived facts and the
//! engine's SHACL report have a stage of their own, [`Stage::Infer`], which
//! no page reads: a page would show them as if a source stated them. The
//! findings are quality issues as well, with the file and line they are
//! about.
//!
//! [`Stage::Infer`]: crate::dataset::Stage::Infer
mod check;
mod findings;
mod input;
mod issue;
mod places;
mod run;
mod sink;
pub use check::DataCheck;
#[cfg(test)]
mod tests;
