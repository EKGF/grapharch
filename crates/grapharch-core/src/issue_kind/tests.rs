use {
    super::*,
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::{NamedOrBlankNode, Quad, Term},
    std::collections::BTreeMap,
};

const ISSUE_KIND: &str = "https://ekgf.org/ontology/data-quality#IssueKind";
const NOTATION: &str = "http://www.w3.org/2004/02/skos/core#notation";
const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const COMMENT: &str = "http://www.w3.org/2000/01/rdf-schema#comment";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// The statements of the shipped issue kinds.
async fn statements() -> Vec<Quad> {
    RdfDocument::turtle(DEFINITIONS, "urn:test:issue-kinds")
        .quads()
        .await
        .expect("issue-kinds.ttl parses")
}

/// Each defined kind and the predicates stated about it.
async fn definitions() -> BTreeMap<String, BTreeMap<String, Vec<Term>>> {
    let mut kinds = BTreeMap::<String, BTreeMap<String, Vec<Term>>>::new();
    for quad in statements().await {
        let NamedOrBlankNode::NamedNode(subject) = quad.subject else {
            continue;
        };
        kinds
            .entry(subject.into_string())
            .or_default()
            .entry(quad.predicate.into_string())
            .or_default()
            .push(quad.object);
    }
    kinds.retain(|_, facts| {
        facts.get(TYPE).is_some_and(|types| {
            types.iter().any(
                |t| matches!(t, Term::NamedNode(n) if n.as_str() == ISSUE_KIND),
            )
        })
    });
    kinds
}

#[tokio::test]
async fn every_kind_is_named_by_its_code() {
    let kinds = definitions().await;
    assert!(kinds.len() > 90, "only {} kinds", kinds.len());
    for (iri, facts) in &kinds {
        let [Term::Literal(code)] = facts[NOTATION].as_slice() else {
            panic!("{iri} has no single skos:notation")
        };
        let kind = IssueKind::for_code(code.value());
        assert_eq!(
            kind.iri().as_str(),
            iri,
            "the IRI of {}",
            code.value()
        );
        assert_eq!(kind.code(), code.value(), "{iri} names its code");
    }
}

#[tokio::test]
async fn every_kind_has_a_label_and_an_explanation() {
    for (iri, facts) in definitions().await {
        for predicate in [LABEL, COMMENT] {
            let values = facts.get(predicate).map(Vec::as_slice).unwrap_or(&[]);
            let [Term::Literal(text)] = values else {
                panic!("{iri} needs one {predicate}")
            };
            assert_eq!(text.language(), Some("en"), "{iri} {predicate}");
            assert!(
                !text.value().trim().is_empty(),
                "{iri} {predicate}"
            );
        }
    }
}

#[test]
fn a_kind_is_read_back_from_its_iri() {
    let kind = IssueKind::for_code("use-case-unknown-parent");
    assert_eq!(
        kind.iri().as_str(),
        "https://ekgf.org/ontology/grapharch#UseCaseUnknownParent"
    );
    assert_eq!(IssueKind::from_iri(kind.iri()).unwrap(), kind);
    assert!(
        IssueKind::from_iri(&NamedNode::new_unchecked(
            "https://ekgf.org/ontology/grapharch#issueCount"
        ))
        .is_err()
    );
}

#[test]
fn a_kind_of_another_vocabulary_has_a_code_and_a_title() {
    for (iri, code, title) in [
        (
            "https://ekgf.org/ontology/data-quality#MemberOfDisjointClasses",
            "data-quality:MemberOfDisjointClasses",
            "Member of classes that exclude each other",
        ),
        (
            "http://www.w3.org/ns/shacl#MinCountConstraintComponent",
            "shacl:MinCountConstraintComponent",
            "Min count constraint",
        ),
        (
            "https://example.org/rules#PortHasBerths",
            "https://example.org/rules#PortHasBerths",
            "Port has berths",
        ),
    ] {
        let kind = IssueKind::from_iri(&NamedNode::new_unchecked(iri)).unwrap();
        assert_eq!(kind.code(), code);
        assert_eq!(IssueKind::for_code(code), kind);
        assert_eq!(kind.foreign_title().as_deref(), Some(title));
    }
    let own = IssueKind::for_code("reasoning-failed");
    assert_eq!(own.foreign_title(), None);
}

#[test]
fn only_defined_codes_are_known() {
    assert!(IssueKind::is_defined("quality-issues-not-listed"));
    assert!(!IssueKind::is_defined("no-such-issue"));
}

#[tokio::test]
async fn every_kind_is_in_exactly_one_group() {
    const GROUP: &str = "https://ekgf.org/ontology/data-quality#IssueGroup";
    const MEMBER: &str = "http://www.w3.org/2004/02/skos/core#member";
    let mut groups = BTreeMap::<String, Vec<String>>::new();
    for quad in statements().await {
        let NamedOrBlankNode::NamedNode(group) = quad.subject else {
            continue;
        };
        if quad.predicate.as_str() == MEMBER {
            let Term::NamedNode(kind) = quad.object else {
                panic!("{group} has a member that is no IRI")
            };
            groups
                .entry(kind.into_string())
                .or_default()
                .push(group.into_string());
        } else if quad.predicate.as_str() == TYPE &&
            matches!(&quad.object, Term::NamedNode(n) if n.as_str() == GROUP)
        {
            assert!(group.as_str().starts_with(crate::namespace::NAMESPACE));
        }
    }
    let kinds = definitions().await;
    for iri in kinds.keys() {
        assert_eq!(
            groups.get(iri).map(Vec::len),
            Some(1),
            "{iri} is in {:?}",
            groups.get(iri)
        );
    }
    assert!(groups.keys().all(|kind| kinds.contains_key(kind)));
}
