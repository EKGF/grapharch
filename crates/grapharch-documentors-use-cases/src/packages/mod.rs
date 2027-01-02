//! What is in each package of a use case: the packaging rules decide which
//! use cases have a package and which parts are inside it, and the file
//! rules decide which files belong to each use case. Only the decision is
//! made here and stated in the knowledge graph; nothing is written to a
//! package yet.
mod decision;
mod files;
mod findings;
mod plan;
mod read;
mod stereotypes;
mod tree;
mod vocabulary;
mod write;

pub use write::PackagesDocumentor;

#[cfg(test)]
mod tests;
