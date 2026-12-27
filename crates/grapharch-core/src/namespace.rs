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

/// SHACL, whose validation reports carry GraphArch's quality issues.
pub const SHACL: &str = "http://www.w3.org/ns/shacl#";
/// PROV-O, which says which run produced a report.
pub const PROV: &str = "http://www.w3.org/ns/prov#";

/// Relates a source to where it is, such as a file at a Git commit.
pub const AT_LOCATION: &str = "http://www.w3.org/ns/prov#atLocation";

/// Whether GraphArch made `source` up to identify it, so that a reader cannot
/// tell from it where the source is.
pub fn is_made_up(source: &str) -> bool { source.starts_with("urn:grapharch:") }
/// The W3C Data Quality Vocabulary, which links documented data to its
/// quality report.
pub const DQV: &str = "http://www.w3.org/ns/dqv#";

/// A SHACL term.
pub fn shacl(local: &str) -> oxrdf::NamedNode {
    oxrdf::NamedNode::new_unchecked(format!("{SHACL}{local}"))
}

/// A PROV-O term.
pub fn prov(local: &str) -> oxrdf::NamedNode {
    oxrdf::NamedNode::new_unchecked(format!("{PROV}{local}"))
}

/// A Data Quality Vocabulary term.
pub fn dqv(local: &str) -> oxrdf::NamedNode {
    oxrdf::NamedNode::new_unchecked(format!("{DQV}{local}"))
}
