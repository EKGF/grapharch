//! The statements about a page that documentors write most.
use {
    grapharch_core::namespace::{RDF_TYPE, term},
    oxrdf::{Literal, NamedNode, Term},
};

/// `subject` has `object` for the GraphArch property `field`, or for
/// `rdf:type` when it is `type`.
pub fn quad(
    subject: &NamedNode,
    field: &str,
    object: impl Into<Term>,
) -> oxrdf::Quad {
    oxrdf::Quad::new(
        subject.clone(),
        if field == "type" {
            NamedNode::new_unchecked(RDF_TYPE)
        } else {
            term(field)
        },
        object,
        oxrdf::GraphName::DefaultGraph,
    )
}

/// The title of `subject`.
pub fn title_quad(subject: &NamedNode, title: &str) -> oxrdf::Quad {
    oxrdf::Quad::new(
        subject.clone(),
        NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
        Literal::new_simple_literal(title),
        oxrdf::GraphName::DefaultGraph,
    )
}
