//! Which pattern terms an RDF4J statement read sends in its request URI.
use {
    super::StatementPattern,
    oxrdf::{GraphName, Literal, NamedNode, Quad},
};

fn quad(object: &Literal) -> Quad {
    Quad::new(
        NamedNode::new_unchecked("urn:s"),
        NamedNode::new_unchecked("urn:p"),
        object.clone(),
        GraphName::NamedNode(NamedNode::new_unchecked("urn:g")),
    )
}

#[test]
fn a_term_too_long_for_the_uri_is_matched_on_the_returned_statements() {
    let long = Literal::new_simple_literal("x".repeat(70 * 1024));
    let other = Literal::new_simple_literal("y".repeat(70 * 1024));
    let wanted = quad(&long);
    let pattern = StatementPattern::new(
        Some(wanted.subject.as_ref()),
        Some(wanted.predicate.as_ref()),
        Some(wanted.object.as_ref()),
        Some(wanted.graph_name.as_ref()),
    );
    let parameters = pattern.parameters();
    assert_eq!(
        parameters.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        ["subj", "pred", "context"]
    );
    assert!(parameters.iter().map(|(_, v)| v.len()).sum::<usize>() < 1024);
    assert!(pattern.matches(&wanted));
    assert!(!pattern.matches(&quad(&other)));
}

#[test]
fn short_terms_are_all_sent_in_the_uri() {
    let short = Literal::new_simple_literal("short");
    let wanted = quad(&short);
    let pattern = StatementPattern::new(
        None,
        None,
        Some(wanted.object.as_ref()),
        Some(oxrdf::GraphNameRef::DefaultGraph),
    );
    assert_eq!(pattern.parameters(), [
        ("obj", "\"short\""),
        ("context", "null")
    ]);
    assert!(pattern.matches(&wanted));
}
