//! The namespaces of RDF, RDF Schema and OWL, whose terms need no
//! declaration.
use iri_rfc3987::Iri;

pub(crate) const OWL: &str = "http://www.w3.org/2002/07/owl#";
pub(crate) const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub(crate) const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";

/// Whether `term` is a term of RDF, RDF Schema or OWL.
pub(crate) fn is_reserved(term: &Iri<String>) -> bool {
    [RDF, RDFS, OWL]
        .iter()
        .any(|namespace| term.as_str().starts_with(namespace))
}
