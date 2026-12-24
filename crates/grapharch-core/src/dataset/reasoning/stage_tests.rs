use {
    super::*,
    crate::{
        build_policy::{BuildPolicy, Verdict},
        dataset::Dataset,
    },
    inference_engine::reasoning::RunLimits,
    oxrdf::{GraphName, NamedNode, Quad},
    std::num::{NonZeroU32, NonZeroU64},
};

const PROJECT: &str = "urn:p";
const SUB: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";

fn subclass(sub: &str, sup: &str) -> Quad {
    Quad::new(
        NamedNode::new_unchecked(sub),
        NamedNode::new_unchecked(SUB),
        NamedNode::new_unchecked(sup),
        GraphName::DefaultGraph,
    )
}

async fn collect(dataset: &Dataset, source: &str, quads: Vec<Quad>) {
    let attempt = dataset.begin(PROJECT, "urn:c", source, "r1").await.unwrap();
    attempt.push(quads).await.unwrap();
    attempt.complete().await.unwrap();
}

/// The issue codes a pinned project snapshot carries.
async fn issue_codes(dataset: &Dataset, snapshot: &NamedNode) -> Vec<String> {
    let pattern = Dataset::logical_pattern(
        snapshot,
        &format!(
            "?issue {} ?kind",
            crate::namespace::shacl("sourceConstraintComponent")
        ),
        0,
    );
    let mut rows = dataset
        .select(format!("SELECT ?kind WHERE {{ {pattern} }}"))
        .await
        .unwrap();
    let mut codes = Vec::new();
    while let Some(row) = rows.next().await.unwrap() {
        let Some(oxrdf::Term::NamedNode(kind)) = row.get("kind") else {
            panic!("an issue's kind must be an IRI")
        };
        codes
            .push(crate::issue_kind::IssueKind::from_iri(kind).unwrap().code());
    }
    codes
}

fn tiny() -> ReasoningBudget {
    ReasoningBudget::new(
        RunLimits::new(
            NonZeroU32::new(20).unwrap(),
            NonZeroU64::new(100).unwrap(),
            NonZeroU64::new(10000).unwrap(),
        ),
        NonZeroU64::new(1).unwrap(),
    )
}

#[tokio::test]
async fn documentation_input_carries_inference_without_a_reason_run() {
    let dataset = Dataset::memory().unwrap();
    collect(&dataset, "s", vec![
        subclass("urn:A", "urn:B"),
        subclass("urn:B", "urn:C"),
    ])
    .await;
    let input = dataset.snapshot_document_input_for(PROJECT).await.unwrap();
    assert!(
        dataset
            .contains(&input, subclass("urn:A", "urn:C"))
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn later_collection_recomputes_inference_instead_of_failing() {
    let dataset = Dataset::memory().unwrap();
    collect(&dataset, "s", vec![subclass("urn:A", "urn:B")]).await;
    dataset.snapshot_for(PROJECT).await.unwrap();
    collect(&dataset, "t", vec![subclass("urn:B", "urn:C")]).await;
    let snapshot = dataset.snapshot_for(PROJECT).await.unwrap();
    assert!(
        dataset
            .contains(&snapshot, subclass("urn:A", "urn:C"))
            .await
            .unwrap()
    );
    dataset.ensure_ready(PROJECT).await.unwrap();
}

#[tokio::test]
async fn exhausted_budget_is_a_quality_issue_and_the_build_goes_on() {
    let dataset = Dataset::memory().unwrap().with_reasoning_budget(tiny());
    collect(&dataset, "s", vec![
        subclass("urn:A", "urn:B"),
        subclass("urn:B", "urn:C"),
    ])
    .await;
    let snapshot = dataset.snapshot_for(PROJECT).await.unwrap();
    assert_eq!(issue_codes(&dataset, &snapshot).await, [
        "reasoning-budget-exhausted"
    ]);
    assert!(
        !dataset
            .contains(&snapshot, subclass("urn:A", "urn:C"))
            .await
            .unwrap()
    );
    dataset.ensure_ready(PROJECT).await.unwrap();
    // The issue is kept for this input: no second run, no second issue.
    let again = dataset.snapshot_for(PROJECT).await.unwrap();
    assert_eq!(again, snapshot);
}

#[tokio::test]
async fn exhausted_budget_fails_fail_fast_and_strict_builds() {
    let dataset = Dataset::memory().unwrap().with_reasoning_budget(tiny());
    collect(&dataset, "s", vec![
        subclass("urn:A", "urn:B"),
        subclass("urn:B", "urn:C"),
    ])
    .await;
    let snapshot = dataset.snapshot_for(PROJECT).await.unwrap();
    assert_eq!(issue_codes(&dataset, &snapshot).await.len(), 1);
    let issue = ReasoningIssue::BudgetExhausted {
        graph: "DEFAULT".to_owned(),
        limit: "scratch bytes",
    }
    .diagnostic(&NamedNode::new_unchecked(PROJECT));
    assert!(BuildPolicy::Lenient.admit(issue.clone()).is_ok());
    assert!(BuildPolicy::FailFast.admit(issue.clone()).is_err());
    assert!(matches!(
        BuildPolicy::from_flags(
            Some(crate::diagnostics::Severity::Error),
            false
        )
        .verdict([&issue]),
        Verdict::Failed { .. }
    ));
}

/// Every snapshot checks that inference is current, so the check must not
/// compare the contributions pairwise.
#[tokio::test]
async fn inference_of_a_project_with_many_sources_stays_current() {
    let dataset = Dataset::memory().unwrap();
    for source in 0..1500 {
        collect(&dataset, &format!("s{source}"), vec![subclass(
            &format!("urn:berth:{source}"),
            "urn:Berth",
        )])
        .await;
    }
    let snapshot = dataset.snapshot_for(PROJECT).await.unwrap();
    assert_eq!(
        dataset.snapshot_for(PROJECT).await.unwrap(),
        snapshot
    );
    collect(&dataset, "late", vec![subclass(
        "urn:Berth",
        "urn:Place",
    )])
    .await;
    let later = dataset.snapshot_for(PROJECT).await.unwrap();
    assert!(
        dataset
            .contains(&later, subclass("urn:berth:7", "urn:Place"))
            .await
            .unwrap()
    );
}
