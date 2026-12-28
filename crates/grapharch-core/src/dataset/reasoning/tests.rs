use {
    crate::{
        dataset::{CONTROL, Dataset, Stage},
        namespace::term,
    },
    oxrdf::{GraphName, NamedNode, Quad, Term},
    tokio_util::sync::CancellationToken,
};

const SUB: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

fn selected() -> GraphName { NamedNode::new_unchecked("urn:selected").into() }

async fn fixture() -> anyhow::Result<Dataset> {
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
    Ok(dataset)
}

#[tokio::test]
async fn source_update_rejects_stale_reason_promotion() -> anyhow::Result<()> {
    let dataset = fixture().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            Stage::Reason,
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
    let dataset = fixture().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            Stage::Reason,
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
    let dataset = fixture().await?;
    let result = dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
async fn cancellation_at_promotion_rejects_complete_staging()
-> anyhow::Result<()> {
    let dataset = fixture().await?;
    let input = dataset.snapshot_collected_for("urn:p").await?;
    let attempt = dataset
        .begin_stage(
            "urn:p",
            "urn:reason",
            "selected",
            "r1",
            Stage::Reason,
        )
        .await?;
    attempt.bind_reason_input(&input, "urn:p").await?;
    let asserted_count = dataset.active_count().await?;
    let cancellation = CancellationToken::new();
    cancellation.cancel();
    assert!(attempt.complete_cancellable(cancellation).await.is_err());
    assert_eq!(dataset.active_count().await?, asserted_count);
    Ok(())
}

#[tokio::test]
async fn document_input_includes_current_inference_without_feeding_it_back()
-> anyhow::Result<()> {
    let dataset = fixture().await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
    let dataset = fixture().await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
    let dataset = fixture().await?;
    let pending = dataset
        .begin("urn:other-project", "urn:c", "source", "r1")
        .await?;
    let report = dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
        .await?;
    assert_eq!(report.inferred, 3);
    let before = dataset.snapshot_for("urn:p").await?;
    pending.complete().await?;
    assert_eq!(dataset.snapshot_for("urn:p").await?, before);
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
    let consequence = Quad::new(
        NamedNode::new("urn:A")?,
        NamedNode::new(SUB)?,
        NamedNode::new("urn:C")?,
        graph,
    );
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
        .await?;
    dataset.remove("urn:p", "urn:c", "one").await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
    let dataset = fixture().await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
        .await?;
    let before = dataset.snapshot_for("urn:p").await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
        .await?;
    assert_eq!(dataset.snapshot_for("urn:p").await?, before);
    Ok(())
}

#[tokio::test]
async fn new_source_contribution_invalidates_reasoning_input()
-> anyhow::Result<()> {
    let dataset = fixture().await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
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
            Stage::Reason,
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

/// The statements of the Reason stage about the facts, without its record.
async fn inferred(dataset: &Dataset) -> anyhow::Result<Vec<String>> {
    let snapshot = dataset.snapshot_for("urn:p").await?;
    let pattern = Dataset::logical_pattern(&snapshot, "?s ?p ?o", 0);
    let mut rows = dataset
        .select(format!(
            "SELECT ?s ?p ?o WHERE {{ {pattern} {} FILTER(?p IN (<{SUB}>, \
             <{TYPE}>)) }} ORDER BY ?s ?p ?o",
            Dataset::logical_stage(Stage::Reason, 0)
        ))
        .await?;
    let mut facts = Vec::new(); // bounded: the facts of a test.
    while let Some(row) = rows.next().await? {
        facts.push(format!("{} {} {}", row["s"], row["p"], row["o"]));
    }
    Ok(facts)
}

#[tokio::test]
async fn both_rules_apply_to_the_selected_graph_alone() -> anyhow::Result<()> {
    let dataset = fixture().await?;
    let report = dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
        .await?;
    assert_eq!(report.inferred, 3);
    let expected = [
        format!("<urn:A> <{SUB}> <urn:C>"),
        format!("<urn:x> <{TYPE}> <urn:B>"),
        format!("<urn:x> <{TYPE}> <urn:C>"),
    ];
    let mut found = inferred(&dataset).await?;
    // The graph of the last statement is reasoned over as well, on its own.
    found.retain(|fact| !fact.contains("hidden"));
    assert_eq!(found, expected);
    Ok(())
}

#[tokio::test]
async fn blank_nodes_keep_their_names() -> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let source = dataset.begin("urn:p", "urn:c", "source", "r1").await?;
    let part = oxrdf::BlankNode::new("scoped-source-blank")?;
    source
        .push(vec![
            Quad::new(
                part,
                NamedNode::new_unchecked(TYPE),
                NamedNode::new_unchecked("urn:A"),
                selected(),
            ),
            Quad::new(
                NamedNode::new_unchecked("urn:A"),
                NamedNode::new_unchecked(SUB),
                NamedNode::new_unchecked("urn:B"),
                selected(),
            ),
        ])
        .await?;
    source.complete().await?;
    assert_eq!(inferred(&dataset).await?, [format!(
        "_:scoped-source-blank <{TYPE}> <urn:B>"
    )]);
    Ok(())
}

#[tokio::test]
async fn a_cancelled_run_keeps_the_last_publication() -> anyhow::Result<()> {
    let dataset = fixture().await?;
    dataset
        .reason_subclasses("urn:p", selected(), CancellationToken::new())
        .await?;
    let previous = dataset.snapshot_for("urn:p").await?;
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(
        dataset
            .reason_subclasses("urn:p", selected(), cancelled)
            .await
            .is_err()
    );
    assert_eq!(dataset.snapshot_for("urn:p").await?, previous);
    Ok(())
}

#[tokio::test]
async fn a_run_keeps_a_record_of_its_input_and_engine() -> anyhow::Result<()> {
    let dataset = fixture().await?;
    let directory = tempfile::tempdir()?;
    let export = directory.path().join("reasoned.nq");
    dataset.snapshot_for("urn:p").await?;
    dataset.export(export.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(export).await?;
    let pattern = Dataset::logical_pattern(
        &restored.snapshot_for("urn:p").await?,
        &format!(
            "?run {} \"rdfs-subclass\" ; {} ?engine ; {} ?catalogue ; {} \
             \"<urn:selected>\" ; <http://www.w3.org/ns/prov#wasDerivedFrom> \
             ?input",
            term("reasonProfile"),
            term("reasonEngine"),
            term("reasonRuleCatalogue"),
            term("reasonSelectedGraph")
        ),
        0,
    );
    let mut rows = restored
        .select(format!("SELECT ?run WHERE {{ {pattern} }}"))
        .await?;
    assert!(rows.next().await?.is_some());
    assert!(rows.next().await?.is_none());
    Ok(())
}
