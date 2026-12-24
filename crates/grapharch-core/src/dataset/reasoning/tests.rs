use {
    super::*,
    crate::dataset::Dataset,
    inference_engine::reasoning::{
        ExecutionProfile,
        Reasoner,
        ReasoningStore,
        RunLimits,
        TripleCursor,
        TripleSource,
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
    std::num::{NonZeroU32, NonZeroU64},
};

fn iri(value: &str) -> Term { NamedNode::new_unchecked(value).into() }
fn triple(s: &str, p: &str, o: &str) -> [Term; 3] { [iri(s), iri(p), iri(o)] }
const SUB: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

async fn fixture() -> anyhow::Result<(Dataset, Adapter)> {
    let dataset = Dataset::memory()?;
    let source = dataset.begin("urn:p", "urn:c", "source", "r1").await?;
    source
        .push(vec![
            Quad::new(
                NamedNode::new_unchecked("urn:A"),
                NamedNode::new_unchecked(SUB),
                NamedNode::new_unchecked("urn:B"),
                NamedNode::new_unchecked("urn:selected"),
            ),
            Quad::new(
                NamedNode::new_unchecked("urn:B"),
                NamedNode::new_unchecked(SUB),
                NamedNode::new_unchecked("urn:C"),
                NamedNode::new_unchecked("urn:selected"),
            ),
            Quad::new(
                NamedNode::new_unchecked("urn:x"),
                NamedNode::new_unchecked(TYPE),
                NamedNode::new_unchecked("urn:A"),
                NamedNode::new_unchecked("urn:selected"),
            ),
            Quad::new(
                NamedNode::new_unchecked("urn:C"),
                NamedNode::new_unchecked(SUB),
                NamedNode::new_unchecked("urn:hidden"),
                NamedNode::new_unchecked("urn:excluded"),
            ),
        ])
        .await?;
    source.complete().await?;
    let snapshot = dataset.snapshot_collected_for("urn:p").await?;
    let adapter = Adapter::new(
        dataset.clone(),
        snapshot,
        GraphName::NamedNode(NamedNode::new_unchecked("urn:selected")),
    )
    .await?;
    Ok((dataset, adapter))
}

#[tokio::test]
async fn executable_subclass_profile_isolated_and_round_snapshots_immutable()
-> anyhow::Result<()> {
    let (dataset, mut adapter) = fixture().await?;
    let before = adapter.snapshot().await?;
    let asserted_count = dataset.active_count().await?;
    let limits = RunLimits::new(
        NonZeroU32::new(20).unwrap(),
        NonZeroU64::new(100).unwrap(),
        NonZeroU64::new(10000).unwrap(),
    );
    let report = Reasoner::new(ExecutionProfile::RdfsSubclass, limits)
        .run(&mut adapter)
        .await?;
    assert_eq!(report.inferred, 3);
    for fact in [
        triple("urn:A", SUB, "urn:C"),
        triple("urn:x", TYPE, "urn:B"),
        triple("urn:x", TYPE, "urn:C"),
    ] {
        assert!(adapter.contains(&fact).await?);
    }
    assert!(
        !adapter
            .contains(&triple("urn:x", TYPE, "urn:hidden"))
            .await?
    );
    let mut old = before
        .scan([Some(iri("urn:x")), Some(iri(TYPE)), Some(iri("urn:C"))])
        .await?;
    assert!(old.next().await?.is_none());
    assert_eq!(
        dataset.active_count().await?,
        asserted_count,
        "scratch must not promote assertions"
    );
    adapter.discard().await?;
    Ok(())
}

#[tokio::test]
async fn source_update_rejects_stale_reason_promotion() -> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            super::super::Stage::Reason,
        )
        .await?;
    attempt.bind_reason_input(&input, "urn:p").await?;
    dataset
        .begin("urn:p", "urn:c", "source", "r2")
        .await?
        .complete()
        .await?;
    assert!(attempt.complete().await.is_err());
    Ok(())
}

#[tokio::test]
async fn completed_reason_is_separate_and_invalidated_by_source_deletion()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            super::super::Stage::Reason,
        )
        .await?;
    attempt.bind_reason_input(&input, "urn:p").await?;
    let inferred = Quad::new(
        NamedNode::new_unchecked("urn:A"),
        NamedNode::new_unchecked(SUB),
        NamedNode::new_unchecked("urn:C"),
        NamedNode::new_unchecked("urn:selected"),
    );
    attempt.push(vec![inferred.clone()]).await?;
    attempt.complete().await?;
    let published = dataset.snapshot_for("urn:p").await?;
    assert!(dataset.contains(&published, inferred.clone()).await?);
    assert!(
        !dataset
            .contains(
                &dataset.snapshot_collected_for("urn:p").await?,
                inferred.clone()
            )
            .await?
    );
    dataset.remove("urn:p", "urn:c", "source").await?;
    assert!(dataset.snapshot_for("urn:p").await.is_err());
    let mut captures = dataset
        .select(
            "SELECT ?g WHERE { GRAPH ?g { ?s ?p ?o } \
             FILTER(STRSTARTS(STR(?g), \"urn:grapharch:capture:\")) } LIMIT 1"
                .to_owned(),
        )
        .await?;
    assert!(
        captures.next().await?.is_none(),
        "rejected capture must be discarded"
    );
    assert!(dataset.contains(&published, inferred).await?);
    Ok(())
}

#[tokio::test]
async fn successful_inference_survives_export_and_recomputes_after_deletion()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let config = ReasoningConfig::new(
        GraphName::NamedNode(NamedNode::new_unchecked("urn:selected")),
        RunLimits::new(
            NonZeroU32::new(20).unwrap(),
            NonZeroU64::new(100).unwrap(),
            NonZeroU64::new(10000).unwrap(),
        ),
        NonZeroU64::new(1024 * 1024).unwrap(),
    );
    let result = dataset
        .reason_subclasses(
            "urn:p",
            config.clone(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    assert_eq!(result.inferred, 3);
    let published = dataset.snapshot_for("urn:p").await?;
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("reasoned.nq");
    dataset.export(file.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(file).await?;
    let consequence = Quad::new(
        NamedNode::new_unchecked("urn:x"),
        NamedNode::new_unchecked(TYPE),
        NamedNode::new_unchecked("urn:C"),
        NamedNode::new_unchecked("urn:selected"),
    );
    assert!(restored.contains(&published, consequence.clone()).await?);
    restored.remove("urn:p", "urn:c", "source").await?;
    assert!(restored.snapshot().await.is_err());
    let rerun = restored
        .reason_subclasses(
            "urn:p",
            config,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    assert_eq!(rerun.inferred, 0);
    assert!(
        !restored
            .contains(
                &restored.snapshot_for("urn:p").await?,
                consequence
            )
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn cancelled_or_over_budget_run_keeps_last_publication_and_cleans_scratch()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let limits = RunLimits::new(
        NonZeroU32::new(20).unwrap(),
        NonZeroU64::new(100).unwrap(),
        NonZeroU64::new(10000).unwrap(),
    );
    let selected =
        GraphName::NamedNode(NamedNode::new_unchecked("urn:selected"));
    let normal = ReasoningConfig::new(
        selected.clone(),
        limits,
        NonZeroU64::new(1024 * 1024).unwrap(),
    );
    dataset
        .reason_subclasses(
            "urn:p",
            normal.clone(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    let previous = dataset.snapshot_for("urn:p").await?;
    let cancelled = tokio_util::sync::CancellationToken::new();
    cancelled.cancel();
    assert!(
        dataset
            .reason_subclasses("urn:p", normal, cancelled)
            .await
            .is_err()
    );
    let tiny =
        ReasoningConfig::new(selected, limits, NonZeroU64::new(1).unwrap());
    assert!(
        dataset
            .reason_subclasses(
                "urn:p",
                tiny,
                tokio_util::sync::CancellationToken::new()
            )
            .await
            .is_err()
    );
    assert_eq!(dataset.snapshot_for("urn:p").await?, previous);
    let mut scratch = dataset
        .select(
            "SELECT ?g WHERE { GRAPH ?g { ?s ?p ?o } \
             FILTER(STRSTARTS(STR(?g), \"urn:grapharch:reason-scratch:\")) } \
             LIMIT 1"
                .to_owned(),
        )
        .await?;
    assert!(scratch.next().await?.is_none());
    Ok(())
}

#[tokio::test]
async fn generalized_scratch_preserves_blank_and_literal_lexical_identity()
-> anyhow::Result<()> {
    let (_, mut adapter) = fixture().await?;
    let blank = Term::BlankNode(oxrdf::BlankNode::new("scoped-source-blank")?);
    let datatype =
        NamedNode::new_unchecked("http://www.w3.org/2001/XMLSchema#integer");
    let lexical = Term::Literal(oxrdf::Literal::new_typed_literal(
        "01",
        datatype.clone(),
    ));
    let canonical =
        Term::Literal(oxrdf::Literal::new_typed_literal("1", datatype));
    adapter
        .stage(
            [blank.clone(), iri("urn:p"), lexical.clone()],
            None,
        )
        .await?;
    adapter
        .stage(
            [lexical.clone(), iri("urn:p"), blank.clone()],
            None,
        )
        .await?;
    assert!(
        adapter
            .contains(&[blank.clone(), iri("urn:p"), lexical.clone()])
            .await?
    );
    assert!(
        !adapter
            .contains(&[blank.clone(), iri("urn:p"), canonical])
            .await?
    );
    let round = adapter.snapshot().await?;
    let mut cursor = round
        .scan([Some(lexical.clone()), Some(iri("urn:p")), None])
        .await?;
    assert_eq!(
        cursor.next().await?,
        Some([lexical, iri("urn:p"), blank])
    );
    assert!(cursor.next().await?.is_none());
    adapter.discard().await?;
    Ok(())
}

#[tokio::test]
async fn cancellation_at_promotion_rejects_complete_staging()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            super::super::Stage::Reason,
        )
        .await?;
    attempt.bind_reason_input(&input, "urn:p").await?;
    let asserted_count = dataset.active_count().await?;
    let cancellation = tokio_util::sync::CancellationToken::new();
    cancellation.cancel();
    assert!(attempt.complete_cancellable(cancellation).await.is_err());
    assert_eq!(dataset.active_count().await?, asserted_count);
    Ok(())
}

#[tokio::test]
async fn published_reasoning_retains_engine_catalogue_and_statement_evidence()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let limits = RunLimits::new(
        NonZeroU32::new(20).unwrap(),
        NonZeroU64::new(100).unwrap(),
        NonZeroU64::new(10000).unwrap(),
    );
    dataset
        .reason_subclasses(
            "urn:p",
            ReasoningConfig::new(
                GraphName::NamedNode(NamedNode::new_unchecked("urn:selected")),
                limits,
                NonZeroU64::new(1024 * 1024).unwrap(),
            ),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    let directory = tempfile::tempdir()?;
    let export = directory.path().join("evidence.nq");
    dataset.export(export.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(export).await?;
    let dataset = restored;
    let snapshot = dataset.snapshot_for("urn:p").await?;
    let engine = Reasoner::new(ExecutionProfile::RdfsSubclass, limits);
    for (predicate, value) in [
        ("reasonEngine", engine.implementation_version()),
        ("reasonRuleCatalogue", engine.rule_catalogue()),
    ] {
        let pattern = Dataset::logical_pattern(
            &snapshot,
            &format!(
                "?run {} {}",
                term(predicate),
                oxrdf::Literal::new_simple_literal(value)
            ),
            0,
        );
        let mut rows = dataset
            .select(format!("SELECT ?run WHERE {{ {pattern} }}"))
            .await?;
        assert!(
            rows.next().await?.is_some(),
            "missing {predicate}: {value}"
        );
    }
    let pattern = Dataset::logical_pattern(
        &snapshot,
        &format!(
            "?fact {} ?rule ; {} ?premise ; {} ?source",
            term("reasonRule"),
            term("reasonPremiseOne"),
            term("reasonSelectedGraph")
        ),
        0,
    );
    let mut rows = dataset
        .select(format!("SELECT ?fact WHERE {{ {pattern} }}"))
        .await?;
    assert!(
        rows.next().await?.is_some(),
        "derivation evidence was discarded with scratch"
    );
    Ok(())
}

#[tokio::test]
async fn scratch_cleanup_failure_does_not_promote_reasoning()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            super::super::Stage::Reason,
        )
        .await?;
    attempt.bind_reason_input(&input, "urn:p").await?;
    attempt
        .push(vec![Quad::new(
            NamedNode::new_unchecked("urn:A"),
            NamedNode::new_unchecked(SUB),
            NamedNode::new_unchecked("urn:C"),
            NamedNode::new_unchecked("urn:selected"),
        )])
        .await?;
    let result = super::run::finish_attempt(
        attempt,
        Ok(inference_engine::reasoning::RunReport::default()),
        async {
            Err(std::io::Error::other(
                "injected cleanup storage failure",
            ))
        },
        tokio_util::sync::CancellationToken::new(),
    )
    .await;
    assert!(result.is_err());
    // The unscoped snapshot runs no Reason stage of its own.
    let snapshot = dataset.snapshot().await?;
    assert!(
        !dataset
            .contains(
                &snapshot,
                Quad::new(
                    NamedNode::new_unchecked("urn:A"),
                    NamedNode::new_unchecked(SUB),
                    NamedNode::new_unchecked("urn:C"),
                    NamedNode::new_unchecked("urn:selected"),
                )
            )
            .await?,
        "failed cleanup promoted an inferred fact"
    );
    Ok(())
}

#[tokio::test]
async fn document_input_includes_current_inference_without_feeding_it_back()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let limits = RunLimits::new(
        NonZeroU32::new(20).unwrap(),
        NonZeroU64::new(100).unwrap(),
        NonZeroU64::new(10000).unwrap(),
    );
    dataset
        .reason_subclasses(
            "urn:p",
            ReasoningConfig::new(
                GraphName::NamedNode(NamedNode::new_unchecked("urn:selected")),
                limits,
                NonZeroU64::new(1024 * 1024).unwrap(),
            ),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    let consequence = Quad::new(
        NamedNode::new_unchecked("urn:x"),
        NamedNode::new_unchecked(TYPE),
        NamedNode::new_unchecked("urn:C"),
        NamedNode::new_unchecked("urn:selected"),
    );
    let document_input = dataset.snapshot_document_input_for("urn:p").await?;
    assert!(
        dataset
            .contains(&document_input, consequence.clone())
            .await?
    );
    let collected = dataset.snapshot_collected_for("urn:p").await?;
    assert!(!dataset.contains(&collected, consequence).await?);
    Ok(())
}

#[tokio::test]
async fn reused_version_cleanup_failure_keeps_previous_head()
-> anyhow::Result<()> {
    use super::super::CONTROL;
    let dataset = Dataset::memory()?;
    let first = dataset.begin("urn:p", "urn:c", "source", "r1").await?;
    let first_version = first.version.clone();
    first.complete().await?;
    let second = dataset.begin("urn:p", "urn:c", "source", "r2").await?;
    let second_version = second.version.clone();
    second.complete().await?;
    let reuse = dataset.begin("urn:p", "urn:c", "source", "r1").await?;
    let id = reuse.id.clone();
    dataset
        .run(move |store| {
            store.insert(
                Quad::new(
                    oxrdf::BlankNode::new("malformed-physical-mapping")?,
                    term("attempt"),
                    id,
                    NamedNode::new_unchecked(CONTROL),
                )
                .as_ref(),
            )?;
            Ok(())
        })
        .await?;
    assert!(reuse.complete().await.is_err());
    let mut heads = dataset
        .select(format!(
            "SELECT ?version WHERE {{ GRAPH <{CONTROL}> {{ ?owner {} ?version \
             }} }}",
            term("head"),
        ))
        .await?;
    let head = heads.next().await?.unwrap()["version"].clone();
    assert_eq!(
        head,
        Term::NamedNode(second_version),
        "cleanup failure promoted {first_version}"
    );
    Ok(())
}

#[tokio::test]
async fn reasoned_revision_uses_declared_publication_vocabulary()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    dataset
        .reason_subclasses(
            "urn:p",
            ReasoningConfig::new(
                GraphName::NamedNode(NamedNode::new_unchecked("urn:selected")),
                RunLimits::new(
                    NonZeroU32::new(20).unwrap(),
                    NonZeroU64::new(100).unwrap(),
                    NonZeroU64::new(10000).unwrap(),
                ),
                NonZeroU64::new(1024 * 1024).unwrap(),
            ),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    crate::view::RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:p").await?,
    )
    .require_declared_terms()
    .await?;
    Ok(())
}

#[tokio::test]
async fn unrelated_project_collection_does_not_block_reasoning()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let pending = dataset
        .begin("urn:other-project", "urn:c", "source", "r1")
        .await?;
    let report = dataset
        .reason_subclasses(
            "urn:p",
            ReasoningConfig::new(
                GraphName::NamedNode(NamedNode::new_unchecked("urn:selected")),
                RunLimits::new(
                    NonZeroU32::new(20).unwrap(),
                    NonZeroU64::new(100).unwrap(),
                    NonZeroU64::new(10000).unwrap(),
                ),
                NonZeroU64::new(1024 * 1024).unwrap(),
            ),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    assert_eq!(report.inferred, 3);
    let before = dataset.snapshot_for("urn:p").await?;
    pending.complete().await?;
    assert_eq!(dataset.snapshot_for("urn:p").await?, before);
    Ok(())
}

async fn matches(
    round: &Round,
    pattern: [Option<Term>; 3],
) -> anyhow::Result<Vec<[Term; 3]>> {
    let mut rows = round.scan(pattern).await?;
    let mut found = Vec::new(); // bounded: the test's tuples.
    while let Some(row) = rows.next().await? {
        found.push(row);
    }
    Ok(found)
}

#[tokio::test]
async fn a_probe_with_any_bound_terms_finds_exactly_its_tuples()
-> anyhow::Result<()> {
    let (_, mut adapter) = fixture().await?;
    let quoted: Term = oxrdf::Literal::new_simple_literal("a \"b\"\n").into();
    adapter
        .stage(
            [iri("urn:A"), iri("urn:label"), quoted.clone()],
            None,
        )
        .await?;
    let round = adapter.snapshot().await?;
    let all = matches(&round, [None, None, None]).await?;
    assert_eq!(all.len(), 4);
    for tuple in &all {
        for bound in 0..8_usize {
            let pattern = std::array::from_fn(|position| {
                (bound & (1 << position) != 0).then(|| tuple[position].clone())
            });
            let expected: Vec<[Term; 3]> = all
                .iter()
                .filter(|other| {
                    (0..3).all(|position| {
                        pattern[position]
                            .as_ref()
                            .is_none_or(|term| *term == other[position])
                    })
                })
                .cloned()
                .collect();
            assert_eq!(matches(&round, pattern).await?, expected);
        }
    }
    assert!(adapter.contains(&all[0]).await?);
    assert!(!adapter.contains(&triple("urn:A", SUB, "urn:C")).await?);
    adapter.discard().await?;
    Ok(())
}

#[tokio::test]
async fn a_probe_reads_only_the_tuples_of_its_bound_term() -> anyhow::Result<()>
{
    let (_, mut adapter) = fixture().await?;
    for berth in 0..24000 {
        let berth = format!("urn:berth:{berth}");
        adapter.stage(triple(&berth, TYPE, "urn:A"), None).await?;
    }
    let round = adapter.snapshot().await?;
    let started = std::time::Instant::now();
    matches(&round, [None, Some(iri(TYPE)), None]).await?;
    let everything = started.elapsed();
    let started = std::time::Instant::now();
    for berth in 0..100 {
        let berth = iri(&format!("urn:berth:{berth}"));
        let found =
            matches(&round, [Some(berth), Some(iri(TYPE)), None]).await?;
        assert_eq!(found.len(), 1);
    }
    let probe = started.elapsed() / 100;
    assert!(
        probe * 100 < everything,
        "a probe took {probe:?}, reading everything {everything:?}"
    );
    adapter.discard().await?;
    Ok(())
}

#[tokio::test]
async fn indexed_probes_have_stable_lexical_order() -> anyhow::Result<()> {
    let (_, mut adapter) = fixture().await?;
    for subject in ["urn:z", "urn:a", "urn:m"] {
        adapter
            .stage(triple(subject, "urn:ordered", "urn:value"), None)
            .await?;
    }
    let round = adapter.snapshot().await?;
    let mut rows = round.scan([None, Some(iri("urn:ordered")), None]).await?;
    let mut subjects = Vec::new();
    while let Some([subject, _, _]) = rows.next().await? {
        subjects.push(subject);
    }
    assert_eq!(subjects, [
        iri("urn:a"),
        iri("urn:m"),
        iri("urn:z")
    ]);
    adapter.discard().await?;
    Ok(())
}

#[tokio::test]
async fn deleting_one_proof_preserves_the_other_without_cyclic_self_support()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let graph = NamedNode::new("urn:selected")?;
    for (source, middle) in [("one", "urn:B"), ("two", "urn:D")] {
        let attempt = dataset.begin("urn:p", "urn:c", source, "r1").await?;
        attempt
            .push(vec![
                Quad::new(
                    NamedNode::new("urn:A")?,
                    NamedNode::new(SUB)?,
                    NamedNode::new(middle)?,
                    graph.clone(),
                ),
                Quad::new(
                    NamedNode::new(middle)?,
                    NamedNode::new(SUB)?,
                    NamedNode::new("urn:C")?,
                    graph.clone(),
                ),
                Quad::new(
                    NamedNode::new("urn:C")?,
                    NamedNode::new(SUB)?,
                    NamedNode::new("urn:A")?,
                    graph.clone(),
                ),
            ])
            .await?;
        attempt.complete().await?;
    }
    let config = ReasoningConfig::new(
        graph.clone().into(),
        RunLimits::new(
            NonZeroU32::new(20).unwrap(),
            NonZeroU64::new(100).unwrap(),
            NonZeroU64::new(10000).unwrap(),
        ),
        NonZeroU64::new(1024 * 1024).unwrap(),
    );
    let consequence = Quad::new(
        NamedNode::new("urn:A")?,
        NamedNode::new(SUB)?,
        NamedNode::new("urn:C")?,
        graph,
    );
    dataset
        .reason_subclasses(
            "urn:p",
            config.clone(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    dataset.remove("urn:p", "urn:c", "one").await?;
    dataset
        .reason_subclasses(
            "urn:p",
            config.clone(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    assert!(
        dataset
            .contains(
                &dataset.snapshot_for("urn:p").await?,
                consequence.clone()
            )
            .await?
    );
    dataset.remove("urn:p", "urn:c", "two").await?;
    let report = dataset
        .reason_subclasses(
            "urn:p",
            config,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    assert_eq!(report.inferred, 0);
    assert!(
        !dataset
            .contains(&dataset.snapshot_for("urn:p").await?, consequence)
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn repeated_reasoning_reuses_the_same_semantic_revision()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let config = ReasoningConfig::new(
        NamedNode::new("urn:selected")?.into(),
        RunLimits::new(
            NonZeroU32::new(20).unwrap(),
            NonZeroU64::new(100).unwrap(),
            NonZeroU64::new(10000).unwrap(),
        ),
        NonZeroU64::new(1024 * 1024).unwrap(),
    );
    dataset
        .reason_subclasses(
            "urn:p",
            config.clone(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    let before = dataset.snapshot_for("urn:p").await?;
    dataset
        .reason_subclasses(
            "urn:p",
            config,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    assert_eq!(dataset.snapshot_for("urn:p").await?, before);
    Ok(())
}

#[tokio::test]
async fn new_source_contribution_invalidates_reasoning_input()
-> anyhow::Result<()> {
    let (dataset, adapter) = fixture().await?;
    adapter.discard().await?;
    let config = ReasoningConfig::new(
        NamedNode::new("urn:selected")?.into(),
        RunLimits::new(
            NonZeroU32::new(20).unwrap(),
            NonZeroU64::new(100).unwrap(),
            NonZeroU64::new(10000).unwrap(),
        ),
        NonZeroU64::new(1024 * 1024).unwrap(),
    );
    dataset
        .reason_subclasses(
            "urn:p",
            config,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    dataset
        .begin("urn:p", "urn:new", "new", "r1")
        .await?
        .complete()
        .await?;
    assert!(
        dataset.snapshot().await.is_err(),
        "new collected owner was absent from the Reason input"
    );
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:pending-reason",
            "selected",
            "r1",
            super::super::Stage::Reason,
        )
        .await?;
    attempt.bind_reason_input(&input, "urn:p").await?;
    dataset
        .begin("urn:p", "urn:another", "another", "r1")
        .await?
        .complete()
        .await?;
    assert!(
        attempt.clone().complete().await.is_err(),
        "new source did not reject promotion"
    );
    attempt.abort().await?;
    Ok(())
}

#[tokio::test]
async fn instances_of_named_and_blank_classes_are_premises()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let graph = GraphName::DefaultGraph;
    let berth = oxrdf::BlankNode::new_unchecked("berth");
    let other = oxrdf::BlankNode::new_unchecked("other");
    let quad = |s: &'static str, p: &'static str, o: Term| {
        Quad::new(
            NamedNode::new_unchecked(s),
            NamedNode::new_unchecked(p),
            o,
            graph.clone(),
        )
    };
    let source = dataset.begin("urn:p", "urn:c", "source", "r1").await?;
    source
        .push(vec![
            quad("urn:Quay", SUB, iri("urn:Place")),
            Quad::new(
                berth.clone(),
                NamedNode::new_unchecked(SUB),
                iri("urn:Place"),
                graph.clone(),
            ),
            quad("urn:north", TYPE, iri("urn:Quay")),
            quad("urn:first", TYPE, berth.into()),
            // Neither has a superclass.
            quad("urn:second", TYPE, other.into()),
            quad("urn:ship", TYPE, iri("urn:Ship")),
        ])
        .await?;
    source.complete().await?;
    let snapshot = dataset.snapshot_for("urn:p").await?;
    for (subject, expected) in [
        ("urn:north", true),
        ("urn:first", true),
        ("urn:second", false),
        ("urn:ship", false),
    ] {
        let place = quad(subject, TYPE, iri("urn:Place"));
        assert_eq!(
            dataset.contains(&snapshot, place).await?,
            expected,
            "{subject}"
        );
    }
    Ok(())
}
