//! The GraphArch namespace and the terms every stage writes and reads.

/// Namespace shared by normalized instructions, fragments, and publication
/// plans.
pub const NAMESPACE: &str = "https://ekgf.org/ontology/grapharch#";
/// RDF type predicate.
pub const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// Construct a vocabulary IRI from a trusted local term name.
pub fn term(local: &str) -> oxrdf::NamedNode {
    oxrdf::NamedNode::new_unchecked(format!("{NAMESPACE}{local}"))
}
