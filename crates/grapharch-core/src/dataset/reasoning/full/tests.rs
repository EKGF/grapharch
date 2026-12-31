use {
    crate::{
        dataset::{Dataset, Stage, identity},
        diagnostics::{Diagnostic, Severity},
        namespace::{shacl, term},
        quality_result::QualityResult,
        view::RevisionView,
    },
    anyhow::Result,
    grapharch_rdf_io::rdf::RdfDocument,
    oxrdf::{BlankNode, NamedNode, NamedOrBlankNode, Quad, Term},
};

const PROJECT: &str = "urn:test:harbour";
const PREFIXES: &str = "@prefix : <https://example.org/harbour#> . @prefix \
                        owl: <http://www.w3.org/2002/07/owl#> . @prefix \
                        rdfs: <http://www.w3.org/2000/01/rdf-schema#> . \
                        @prefix sh: <http://www.w3.org/ns/shacl#> . @prefix \
                        xsd: <http://www.w3.org/2001/XMLSchema#> . @prefix \
                        ga: <https://ekgf.org/ontology/grapharch#> . ";

/// `quad` with the names that a collector gives the blank nodes of `source`.
fn named(mut quad: Quad, source: &str) -> Quad {
    let name = |node: &BlankNode| identity("skolem", &[source, node.as_str()]);
    if let NamedOrBlankNode::BlankNode(node) = &quad.subject {
        quad.subject = name(node).into();
    }
    if let Term::BlankNode(node) = &quad.object {
        quad.object = name(node).into();
    }
    quad
}

/// Collect `turtle` as the source `name`, as an RDF collector does if
/// `rdf`, and otherwise as one of another language.
async fn collect(
    dataset: &Dataset,
    name: &str,
    turtle: &str,
    rdf: bool,
) -> Result<()> {
    let quads = RdfDocument::turtle(
        &format!("{PREFIXES}{turtle}"),
        "https://example.org/base",
    )
    .quads()
    .await?
    .into_iter()
    .map(|quad| named(quad, name))
    .collect();
    let attempt = dataset
        .begin(PROJECT, "urn:test:collector", name, turtle)
        .await?;
    attempt.describe(None, rdf).await?;
    attempt.push(quads).await?;
    attempt.complete().await
}

/// The issues that the project's documents have, by code.
async fn issues(dataset: &Dataset) -> Result<Vec<Diagnostic>> {
    let snapshot = dataset.snapshot_for(PROJECT).await?;
    let view = RevisionView::new(dataset.clone(), snapshot);
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?issue WHERE {{ {} }} ORDER BY ?issue",
            view.pattern(
                &format!("?issue a {}", shacl("ValidationResult")),
                0
            )
        ))
        .await?;
    let mut issues = Vec::new();
    while let Some(row) = rows.next().await? {
        let Term::NamedNode(issue) = &row["issue"] else {
            continue;
        };
        issues.push(QualityResult::read(&view, issue).await?);
    }
    issues.sort_by(|a, b| a.code.cmp(&b.code));
    Ok(issues)
}

/// Whether the triple `pattern` holds in what the stage contributed.
async fn holds(dataset: &Dataset, stage: Stage, pattern: &str) -> Result<bool> {
    let mut rows = dataset
        .select(format!(
            "PREFIX : <https://example.org/harbour#> PREFIX sh: \
             <http://www.w3.org/ns/shacl#> SELECT * WHERE {{ GRAPH \
             ?_physical0 {{ {pattern} }} {} }} LIMIT 1",
            Dataset::logical_stage(stage, 0)
        ))
        .await?;
    Ok(rows.next().await?.is_some())
}

#[tokio::test]
async fn what_follows_from_several_sources_is_in_the_graph_but_on_no_page()
-> Result<()> {
    let dataset = Dataset::memory()?;
    collect(
        &dataset,
        "ontology.ttl",
        "<https://example.org/harbour> a owl:Ontology ; owl:imports \
         <https://example.org/port> . :moors rdfs:domain :Ship ; \
         owl:inverseOf :moorsAt . :Ship rdfs:subClassOf [ a \
         owl:Restriction ; owl:onProperty :moors ; owl:minCardinality 1 ] .",
        true,
    )
    .await?;
    collect(&dataset, "data.ttl", ":ada :moors :quay .", true).await?;
    dataset.infer(PROJECT).await?;
    for derived in [":ada a :Ship", ":quay :moorsAt :ada"] {
        assert!(
            holds(&dataset, Stage::Infer, derived).await?,
            "{derived}"
        );
        assert!(!holds(&dataset, Stage::Reason, derived).await?);
    }
    assert!(holds(&dataset, Stage::Infer, "?r a sh:ValidationReport").await?);
    // The import is not loaded, and no rule uses the restriction. The
    // report has notes about them, and no issue does.
    let note = "?r <https://ekgf.org/ontology/data-quality#note> ?import";
    assert!(holds(&dataset, Stage::Infer, note).await?);
    assert_eq!(issues(&dataset).await?, []);
    let snapshots = [
        dataset.snapshot_for(PROJECT).await?,
        dataset.snapshot_document_input_for(PROJECT).await?,
        dataset.snapshot().await?,
    ];
    for snapshot in snapshots {
        let view = RevisionView::new(dataset.clone(), snapshot);
        let ada = NamedNode::new("https://example.org/harbour#ada")?;
        assert_eq!(
            view.optional_by(
                &ada,
                &NamedNode::new(crate::namespace::RDF_TYPE)?
            )
            .await?,
            None
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_contradiction_across_sources_is_an_error_at_its_source() -> Result<()>
{
    let dataset = Dataset::memory()?;
    collect(
        &dataset,
        "ontology.ttl",
        ":Ship owl:disjointWith :Quay .",
        true,
    )
    .await?;
    collect(
        &dataset,
        "data.ttl",
        ":ada a :Ship , :Quay .",
        true,
    )
    .await?;
    dataset.infer(PROJECT).await?;
    let found = issues(&dataset).await?;
    let [issue] = found.as_slice() else {
        panic!("one issue, not {found:?}")
    };
    assert_eq!(issue.code, "data-quality:MemberOfDisjointClasses");
    assert_eq!(issue.severity, Severity::Error);
    assert_eq!(issue.reference, "https://example.org/harbour#ada");
    assert_eq!(
        issue.location.as_ref().map(|at| at.file.as_str()),
        Some("data.ttl")
    );
    Ok(())
}

#[tokio::test]
async fn a_shape_checks_the_data_and_names_the_property() -> Result<()> {
    let dataset = Dataset::memory()?;
    collect(
        &dataset,
        "shapes.ttl",
        ":S a sh:NodeShape ; sh:targetClass :Ship ; sh:property [ sh:path \
         :name ; sh:minCount 1 ; sh:severity sh:Warning ] .",
        true,
    )
    .await?;
    collect(&dataset, "data.ttl", ":ada a :Ship .", true).await?;
    dataset.infer(PROJECT).await?;
    let found = issues(&dataset).await?;
    let [issue] = found.as_slice() else {
        panic!("one issue, not {found:?}")
    };
    assert_eq!(issue.code, "shacl:MinCountConstraintComponent");
    assert_eq!(issue.severity, Severity::Warning);
    assert!(
        issue.message.contains("name"),
        "{}",
        issue.message
    );
    Ok(())
}

#[tokio::test]
async fn an_issue_about_a_blank_node_is_about_the_resource_that_has_it()
-> Result<()> {
    let dataset = Dataset::memory()?;
    collect(
        &dataset,
        "data.ttl",
        ":ada :length [ :metres \"long\"^^xsd:integer ] .",
        true,
    )
    .await?;
    dataset.infer(PROJECT).await?;
    let found = issues(&dataset).await?;
    let [issue] = found.as_slice() else {
        panic!("one issue, not {found:?}")
    };
    assert_eq!(issue.reference, "https://example.org/harbour#ada");
    assert!(!issue.message.contains("_:"), "{}", issue.message);
    Ok(())
}

#[tokio::test]
async fn blank_nodes_are_blank_to_the_engine_and_named_in_the_graph()
-> Result<()> {
    let dataset = Dataset::memory()?;
    collect(
        &dataset,
        "ontology.ttl",
        ":Size owl:oneOf ( :small :large ) . :berth rdfs:range :Berth . :S a \
         sh:NodeShape ; sh:targetClass :Ship ; sh:property [ sh:path :berth ; \
         sh:nodeKind sh:BlankNode ] .",
        true,
    )
    .await?;
    collect(
        &dataset,
        "data.ttl",
        ":ada a :Ship ; :berth [ :number 4 ] .",
        true,
    )
    .await?;
    dataset.infer(PROJECT).await?;
    assert_eq!(issues(&dataset).await?, []);
    assert!(holds(&dataset, Stage::Infer, ":small a :Size").await?);
    // The derived fact is about the node that the source has.
    let mut rows = dataset
        .select(
            "PREFIX : <https://example.org/harbour#> SELECT ?berth WHERE { \
             GRAPH ?source { :ada :berth ?berth } GRAPH ?derived { ?berth a \
             :Berth } }"
                .into(),
        )
        .await?;
    assert!(rows.next().await?.is_some());
    Ok(())
}

#[tokio::test]
async fn only_rdf_sources_are_checked() -> Result<()> {
    let dataset = Dataset::memory()?;
    collect(
        &dataset,
        "page.md",
        ":ada :metres \"long\"^^xsd:integer .",
        false,
    )
    .await?;
    dataset.infer(PROJECT).await?;
    assert_eq!(issues(&dataset).await?, []);
    assert!(!holds(&dataset, Stage::Infer, "?s ?p ?o").await?);
    Ok(())
}

#[tokio::test]
async fn a_corrected_source_loses_its_issue_and_a_project_can_opt_out()
-> Result<()> {
    let wrong = ":ada :metres \"long\"^^xsd:integer .";
    let dataset = Dataset::memory()?;
    collect(&dataset, "data.ttl", wrong, true).await?;
    dataset.infer(PROJECT).await?;
    assert_eq!(issues(&dataset).await?.len(), 1);
    // Nothing changed, so nothing is done again.
    dataset.infer(PROJECT).await?;
    assert_eq!(issues(&dataset).await?.len(), 1);
    collect(&dataset, "data.ttl", ":ada :metres 12 .", true).await?;
    dataset.infer(PROJECT).await?;
    assert_eq!(issues(&dataset).await?, []);
    collect(&dataset, "data.ttl", wrong, true).await?;
    collect(
        &dataset,
        "grapharch.ttl",
        "<urn:test:harbour> ga:inference false .",
        true,
    )
    .await?;
    dataset.infer(PROJECT).await?;
    assert_eq!(issues(&dataset).await?, []);
    assert!(
        dataset
            .select(format!(
                "SELECT ?owner WHERE {{ GRAPH <{}> {{ ?owner {} ?v . ?v {} ?a \
                 . ?a {} \"infer\" }} }}",
                crate::dataset::CONTROL,
                term("head"),
                term("data"),
                term("stage")
            ))
            .await?
            .next()
            .await?
            .is_none()
    );
    Ok(())
}
