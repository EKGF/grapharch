//! The terms that say what is in a package.
use oxrdf::NamedNode;

/// The Use Case Ontology of EKGF.
pub(super) const USE_CASE: &str = "https://ekgf.org/ontology/use-case#";
/// The Package Ontology of EKGF.
const PACKAGE: &str = "https://ekgf.org/ontology/package#";
/// The documentor that decides what is in each package.
pub const PROCESSOR: &str = "urn:grapharch:packages-documentor";

/// A term of the Package Ontology.
pub(super) fn package(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{PACKAGE}{local}"))
}
