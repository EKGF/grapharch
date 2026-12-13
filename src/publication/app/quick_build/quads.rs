//! Statements the zero-configuration defaults write.
use {
    crate::publication::core::namespace::{RDF_TYPE, term},
    oxrdf::{Literal, NamedNode, Term},
};

pub(super) fn quad(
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
pub(super) fn title_quad(subject: &NamedNode, title: &str) -> oxrdf::Quad {
    oxrdf::Quad::new(
        subject.clone(),
        NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
        Literal::new_simple_literal(title),
        oxrdf::GraphName::DefaultGraph,
    )
}
