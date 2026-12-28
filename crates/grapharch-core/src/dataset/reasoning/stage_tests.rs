use {
    super::{
        issue::ReasoningIssue,
        machine::{Machine, Memory},
        resources::{FreeAtStart, OutOfResources, Resources, Shortage},
    },
    crate::{
        build_policy::{BuildPolicy, Verdict},
        dataset::{Dataset, Stage},
    },
    oxrdf::{GraphName, NamedNode, Quad},
    std::{num::NonZeroU64, sync::Arc},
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

const MIB: u64 = 1 << 20;

/// A machine that always has the same free.
struct Fixed(Memory);

impl Machine for Fixed {
    fn memory(&self) -> Option<Memory> { Some(self.0) }

    fn temporary_disk(&self) -> Option<u64> { Some(512 * MIB) }
}

/// A machine with `free` mebibytes of memory, looked at after every fact.
fn machine_with(free: u64) -> Resources {
    let memory = Memory { total: 4096 * MIB, free: free * MIB };
    Resources {
        machine: Arc::new(Fixed(memory)),
        check_every: NonZeroU64::MIN,
        ..Resources::default()
    }
}

/// Four levels, so that three facts follow.
fn hierarchy() -> Vec<Quad> {
    vec![
        subclass("urn:A", "urn:B"),
        subclass("urn:B", "urn:C"),
        subclass("urn:C", "urn:D"),
    ]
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
async fn a_shortage_is_a_quality_issue_and_leaves_no_part_of_the_facts() {
    let dataset = Dataset::memory().unwrap().with_resources(machine_with(100));
    collect(&dataset, "s", hierarchy()).await;
    let snapshot = dataset.snapshot_for(PROJECT).await.unwrap();
    assert_eq!(issue_codes(&dataset, &snapshot).await, [
        "reasoning-out-of-resources"
    ]);
    for (sub, sup) in
        [("urn:A", "urn:C"), ("urn:A", "urn:D"), ("urn:B", "urn:D")]
    {
        assert!(
            !dataset
                .contains(&snapshot, subclass(sub, sup))
                .await
                .unwrap()
        );
    }
    dataset.ensure_ready(PROJECT).await.unwrap();
    // The issue is kept for this input: no second run, no second issue.
    let again = dataset.snapshot_for(PROJECT).await.unwrap();
    assert_eq!(again, snapshot);
}

#[tokio::test]
async fn every_machine_writes_the_same() {
    // bounded: one export per machine.
    let mut exports = Vec::new();
    let directory = tempfile::tempdir().unwrap();
    for free in [300, 4096] {
        let dataset = Dataset::memory()
            .unwrap()
            .with_resources(machine_with(free));
        collect(&dataset, "s", hierarchy()).await;
        dataset.snapshot_for(PROJECT).await.unwrap();
        let file = directory.path().join(format!("{free}.nq"));
        dataset.export(file.clone()).await.unwrap();
        exports.push(
            async_fs_io::read_string_bounded(&file, 1 << 20)
                .await
                .unwrap(),
        );
    }
    assert!(exports[0].contains("<urn:A> <"), "{}", exports[0]);
    assert_eq!(exports[0], exports[1]);
}

fn shortage(shortage: Shortage) -> ReasoningIssue {
    let free =
        FreeAtStart { memory: Some(1536 * MIB), disk: Some(700 * MIB) };
    let failure = OutOfResources { shortage, found: 7, free };
    ReasoningIssue::of(&GraphName::DefaultGraph, &failure.into())
}

#[test]
fn the_message_says_what_ran_out_and_how_much_was_free() {
    let facts = shortage(Shortage::Facts).to_string();
    assert!(
        facts.contains(
            "memory ran out after 7 inferred facts (1.5 GiB was free when it \
             started; how much it needs in total is not known)"
        ),
        "{facts}"
    );
    let work = shortage(Shortage::Work).to_string();
    assert!(
        work.contains(
            "memory and temporary disk space ran out after 7 inferred facts \
             (1.5 GiB of memory and 700 MiB of temporary disk space were free"
        ),
        "{work}"
    );
}

#[test]
fn a_full_disk_and_a_full_memory_are_shortages_and_other_errors_are_not() {
    use {
        super::facts::Refusal,
        inference_engine::engine::{EngineError, Limit, RunCounts, RunEnd},
        std::io,
    };
    type End = Result<RunEnd, EngineError<io::Error, Refusal>>;
    let limit = |limit| End::Ok(RunEnd::Limit(limit, RunCounts::default()));
    let storage =
        |kind: io::ErrorKind| End::Err(EngineError::Storage(kind.into()));
    let sink = |refusal| End::Err(EngineError::Sink(refusal));
    for (end, expected) in [
        (limit(Limit::Memory), Some(Shortage::Work)),
        (limit(Limit::Scratch), Some(Shortage::Work)),
        (
            storage(io::ErrorKind::StorageFull),
            Some(Shortage::Work),
        ),
        (
            Err(EngineError::Storage(io::Error::other(
                io::Error::other(io::Error::from(io::ErrorKind::StorageFull)),
            ))),
            Some(Shortage::Work),
        ),
        (
            Err(EngineError::Evaluation(Box::new(
                io::Error::other(io::Error::from(io::ErrorKind::StorageFull)),
            ))),
            Some(Shortage::Work),
        ),
        (sink(Refusal::OutOfMemory), Some(Shortage::Facts)),
        (limit(Limit::TermBytes), None),
        (storage(io::ErrorKind::PermissionDenied), None),
        (
            sink(Refusal::Dataset(io::Error::other("closed"))),
            None,
        ),
        (Ok(RunEnd::Complete(RunCounts::default())), None),
    ] {
        assert_eq!(Shortage::behind(&end), expected, "{end:?}");
    }
}

#[test]
fn a_shortage_fails_fail_fast_and_strict_builds() {
    let issue = shortage(Shortage::Facts)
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

/// How many times the Reason stage states `quad` in `snapshot`.
async fn inferred(
    dataset: &Dataset,
    snapshot: &NamedNode,
    quad: &Quad,
) -> usize {
    let pattern = Dataset::logical_pattern(
        snapshot,
        &format!(
            "{} {} {}",
            quad.subject, quad.predicate, quad.object
        ),
        0,
    );
    let stage = Dataset::logical_stage(Stage::Reason, 0);
    let mut rows = dataset
        .select(format!("SELECT * WHERE {{ {pattern} {stage} }}"))
        .await
        .unwrap();
    let mut found = 0;
    while rows.next().await.unwrap().is_some() {
        found += 1;
    }
    found
}

fn instance(subject: &str, class: &str) -> Quad {
    Quad::new(
        NamedNode::new_unchecked(subject),
        NamedNode::new_unchecked(
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
        ),
        NamedNode::new_unchecked(class),
        GraphName::DefaultGraph,
    )
}

/// The stated class has no superclass of its own, so it is no premise of
/// any rule; the engine has to know the statement all the same.
#[tokio::test]
async fn a_stated_type_that_also_follows_is_not_inferred_again() {
    let dataset = Dataset::memory().unwrap();
    collect(&dataset, "s", vec![
        subclass("urn:Terminal", "urn:Facility"),
        instance("urn:x", "urn:Terminal"),
        instance("urn:x", "urn:Facility"),
        instance("urn:y", "urn:Terminal"),
    ])
    .await;
    let snapshot = dataset.snapshot_for(PROJECT).await.unwrap();
    let found = |subject| instance(subject, "urn:Facility");
    assert_eq!(
        inferred(&dataset, &snapshot, &found("urn:x")).await,
        0
    );
    assert_eq!(
        inferred(&dataset, &snapshot, &found("urn:y")).await,
        1
    );
}
