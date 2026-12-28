use {
    super::*,
    crate::{
        diagnostics::{Severity, SourceLocation},
        namespace::{dqv, prov, shacl},
    },
    oxrdf::GraphName,
};

fn context() -> Context {
    Context {
        graph:     NamedNode::new_unchecked("urn:grapharch:publications"),
        id:        NamedNode::new_unchecked("urn:grapharch:publication:j"),
        project:   NamedNode::new_unchecked("urn:example:project"),
        about:     NamedNode::new_unchecked("urn:example:target"),
        revision:  NamedNode::new_unchecked("urn:example:revision"),
        processor: NamedNode::new_unchecked("urn:example:renderer"),
        source:    "urn:example:source".to_owned(),
    }
}

fn issue() -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        "publication-failed",
        "It failed.",
        "urn:example:target",
    )
}

#[test]
fn a_publication_reports_its_issues_in_its_own_graph() {
    let context = context();
    let quads = report(&context, "j", &[issue()]).unwrap();
    let quality: GraphName =
        NamedNode::new_unchecked("urn:grapharch:quality:j").into();
    let report = NamedNode::new_unchecked("urn:grapharch:quality-report:j");
    let result = NamedNode::new_unchecked("urn:grapharch:quality-result:j:0");
    let has = |subject: &NamedNode,
               predicate: NamedNode,
               object: Term,
               graph: &GraphName| {
        quads.iter().any(|quad| {
            quad.subject == subject.clone().into() &&
                quad.predicate == predicate &&
                quad.object == object &&
                &quad.graph_name == graph
        })
    };
    let publications: GraphName = context.graph.clone().into();
    assert!(has(
        &context.id,
        term("issue"),
        result.clone().into(),
        &publications
    ));
    assert!(has(
        &context.id,
        term("issueCount"),
        Literal::from(1_i64).into(),
        &publications
    ));
    assert!(has(
        &report,
        shacl("result"),
        result.clone().into(),
        &quality
    ));
    assert!(has(
        &report,
        prov("wasGeneratedBy"),
        context.id.clone().into(),
        &quality
    ));
    assert!(has(
        &context.revision,
        dqv("hasQualityMetadata"),
        NamedNode::new_unchecked("urn:grapharch:quality:j").into(),
        &quality
    ));
    assert!(has(
        &result,
        shacl("sourceConstraintComponent"),
        term("PublicationFailed").into(),
        &quality
    ));
    // Nothing but the publication's own facts stays in its graph.
    assert!(
        quads
            .iter()
            .filter(|quad| quad.graph_name == publications)
            .all(|quad| quad.subject == context.id.clone().into())
    );
}

#[test]
fn a_publication_without_issues_conforms() {
    let quads = report(&context(), "j", &[]).unwrap();
    assert!(quads.iter().any(|quad| {
        quad.predicate == shacl("conforms") &&
            matches!(&quad.object, Term::Literal(value) if value.value() == "true")
    }));
    assert!(!quads.iter().any(|quad| quad.predicate == shacl("result")));
}

/// How often each resource has a body, for the observations `quads`.
fn bodies(quads: Vec<Quad>) -> std::collections::BTreeMap<String, usize> {
    let distinct: std::collections::HashSet<_> = quads.into_iter().collect();
    let mut bodies = std::collections::BTreeMap::new();
    for quad in distinct {
        if quad.predicate == term("body") {
            *bodies.entry(quad.subject.to_string()).or_default() += 1;
        }
    }
    bodies
}

/// A name declared three times gives two issues that differ only in their
/// line. Each fragment may have one body.
#[test]
fn each_observed_issue_has_a_fragment_of_its_own() {
    let observer = Observer {
        project:   "urn:example:project",
        processor: "urn:example:processor",
        source:    "signals.py",
    };
    let about = NamedNode::new_unchecked("urn:example:module");
    let at = |line| {
        let issue = issue().at(SourceLocation::line("signals.py", line));
        observer.quads(&about, issue).unwrap()
    };
    let twice = bodies([at(2), at(3)].concat());
    assert_eq!(twice.into_values().collect::<Vec<_>>(), [1, 1]);
    let same = bodies([at(2), at(2)].concat());
    assert_eq!(same.into_values().collect::<Vec<_>>(), [1]);
}

/// An observation has one source.
#[test]
fn each_source_has_an_observation_of_its_own() {
    let about = NamedNode::new_unchecked("urn:example:module");
    let from = |source| {
        Observer {
            project: "urn:example:project",
            processor: "urn:example:processor",
            source,
        }
        .quads(&about, issue())
        .unwrap()
    };
    let bodies = bodies([from("a.py"), from("b.py")].concat());
    assert_eq!(bodies.into_values().collect::<Vec<_>>(), [1, 1]);
}
