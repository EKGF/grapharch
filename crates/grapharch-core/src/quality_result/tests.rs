use {
    super::*,
    crate::{diagnostics::SourceLocation, namespace::SHACL},
    std::collections::BTreeMap,
};

fn issue() -> Diagnostic {
    Diagnostic::new(
        Severity::Error,
        "unresolved-reference",
        "No such term.",
        "https://example.org/term",
    )
    .at(SourceLocation::line("docs/index.md", 7))
    .suggest("Define the term.")
}

/// The facts of `result`, by the local name or IRI of each predicate.
fn facts(result: &QualityResult<'_>) -> BTreeMap<String, Term> {
    result
        .facts()
        .unwrap()
        .into_iter()
        .map(|(predicate, object)| {
            let name = predicate
                .as_str()
                .strip_prefix(SHACL)
                .map(|local| format!("sh:{local}"))
                .or_else(|| {
                    predicate
                        .as_str()
                        .strip_prefix(crate::namespace::NAMESPACE)
                        .map(|local| format!("ga:{local}"))
                })
                .unwrap_or_else(|| predicate.as_str().to_owned());
            (name, object)
        })
        .collect()
}

#[test]
fn an_issue_is_a_shacl_validation_result() {
    let issue = issue();
    let id = NamedNode::new_unchecked("urn:example:result");
    let about = NamedNode::new_unchecked("urn:example:page");
    let facts = facts(&QualityResult::new(id, &issue).about(about.clone()));
    assert_eq!(facts[RDF_TYPE], shacl("ValidationResult").into());
    assert_eq!(
        facts["sh:resultSeverity"],
        shacl("Violation").into()
    );
    assert_eq!(
        facts["sh:sourceConstraintComponent"],
        term("UnresolvedReference").into()
    );
    assert_eq!(
        facts["sh:resultMessage"],
        Literal::new_simple_literal("No such term.").into()
    );
    assert_eq!(
        facts["sh:focusNode"],
        NamedNode::new_unchecked("https://example.org/term").into()
    );
    assert_eq!(facts["ga:about"], about.into());
    assert_eq!(
        facts["ga:sourceFile"],
        Literal::new_simple_literal("docs/index.md").into()
    );
    assert_eq!(
        facts["ga:suggestedFix"],
        Literal::new_simple_literal("Define the term.").into()
    );
    assert!(facts.contains_key("ga:sourceLine"));
    assert!(!facts.contains_key("ga:inputRevision"));
}

#[test]
fn a_reference_that_is_no_iri_is_the_focus_as_text() {
    for reference in ["", "docs/index.md", "`<source>`"] {
        let focus = QualityResult::focus(reference);
        assert!(matches!(focus, Term::Literal(_)), "{reference}");
        assert_eq!(
            QualityResult::reference(&focus).unwrap(),
            reference
        );
    }
}

#[test]
fn an_issue_reads_back_from_its_four_terms() {
    let issue = issue();
    let facts = facts(&QualityResult::new(
        NamedNode::new_unchecked("urn:example:result"),
        &issue,
    ));
    let read = QualityResult::issue(
        &facts["sh:resultSeverity"],
        &facts["sh:sourceConstraintComponent"],
        &facts["sh:resultMessage"],
        &facts["sh:focusNode"],
    )
    .unwrap();
    assert_eq!(read.severity, issue.severity);
    assert_eq!(read.code, issue.code);
    assert_eq!(read.message, issue.message);
    assert_eq!(read.reference, issue.reference);
}

#[test]
fn every_severity_has_its_shacl_counterpart() {
    for (severity, local) in [
        (Severity::Info, "Info"),
        (Severity::Warning, "Warning"),
        (Severity::Error, "Violation"),
    ] {
        assert_eq!(severity.shacl(), shacl(local));
        assert_eq!(
            Severity::from_shacl(&shacl(local)).unwrap(),
            severity
        );
    }
    assert!(Severity::from_shacl(&term("Error")).is_err());
}

#[test]
fn a_report_says_whether_the_publication_conforms() {
    let graph = NamedNode::new_unchecked("urn:example:quality");
    let report = NamedNode::new_unchecked("urn:example:report");
    let run = NamedNode::new_unchecked("urn:example:job");
    let revision = NamedNode::new_unchecked("urn:example:revision");
    let results = [NamedNode::new_unchecked("urn:example:result")];
    for (results, conforms) in [(&results[..], "false"), (&[][..], "true")] {
        let quads = QualityReport {
            graph: &graph,
            report: &report,
            run: &run,
            revision: &revision,
            results,
        }
        .quads();
        let has = |subject: &NamedNode, predicate: NamedNode, object: Term| {
            quads.iter().any(|quad| {
                quad.subject == subject.clone().into() &&
                    quad.predicate == predicate &&
                    quad.object == object &&
                    quad.graph_name == graph.clone().into()
            })
        };
        assert!(has(
            &report,
            NamedNode::new_unchecked(RDF_TYPE),
            shacl("ValidationReport").into()
        ));
        assert!(has(
            &report,
            shacl("conforms"),
            Literal::new_typed_literal(
                conforms,
                NamedNode::new_unchecked(BOOLEAN)
            )
            .into()
        ));
        assert!(has(
            &report,
            prov("wasGeneratedBy"),
            run.clone().into()
        ));
        assert!(has(
            &revision,
            dqv("hasQualityMetadata"),
            graph.clone().into()
        ));
        assert_eq!(
            quads
                .iter()
                .filter(|q| q.predicate == shacl("result"))
                .count(),
            results.len()
        );
    }
}
