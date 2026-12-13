//! Cross-process reasoning must retain its result and provenance in the KG.
use {
    anyhow::{Result, ensure},
    grapharch::publication::core::dataset::Dataset,
    tokio::process::Command,
};

#[tokio::test]
async fn cli_reasoning_survives_source_removal_export_and_restore() -> Result<()>
{
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("source.ttl");
    let store = directory.path().join("store");
    let export = directory.path().join("reasoned.nq");
    async_fs_io::write_bytes(
        &source,
        (r#"
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:p> a <https://ekgf.org/ontology/grapharch#Project> .
<urn:A> rdfs:subClassOf <urn:B> .
<urn:B> rdfs:subClassOf <urn:C> .
<urn:x> a <urn:A> .
"#)
        .as_ref(),
    )
    .await?;
    let collected = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "collect", "--store"])
        .arg(&store)
        .args([
            "--project",
            "urn:p",
            "--collector",
            "urn:c",
            "--kind",
            "rdf",
            "--source",
        ])
        .arg(&source)
        .output()
        .await?;
    ensure!(
        collected.status.success(),
        "{}",
        String::from_utf8_lossy(&collected.stderr)
    );
    let reasoned = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "reason", "--store"])
        .arg(&store)
        .args([
            "--project",
            "urn:p",
            "--profile",
            "rdfs-subclass",
            "--default-graph",
            "--rounds",
            "20",
            "--inferred",
            "100",
            "--matches",
            "10000",
            "--scratch-bytes",
            "1048576",
        ])
        .output()
        .await?;
    ensure!(
        reasoned.status.success(),
        "{}",
        String::from_utf8_lossy(&reasoned.stderr)
    );
    async_fs_io::remove_file(source).await?;
    let assembled = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "assemble", "--store"])
        .arg(&store)
        .args(["--project", "urn:p"])
        .output()
        .await?;
    ensure!(
        assembled.status.success(),
        "{}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let dataset = Dataset::open(store).await?;
    dataset.export(export.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(export).await?;
    let snapshot = restored.snapshot_for("urn:p").await?;
    let pattern = Dataset::logical_pattern(&snapshot, "<urn:x> a <urn:C>", 0);
    let mut rows = restored
        .select(format!("SELECT * WHERE {{ {pattern} }}"))
        .await?;
    ensure!(
        rows.next().await?.is_some(),
        "restored KG lost inference"
    );
    Ok(())
}

#[tokio::test]
async fn inferred_generalization_is_dashed_labelled_and_retained() -> Result<()>
{
    use {
        grapharch::publication::{
            collectors::rdf::RdfFile,
            core::{
                Collector,
                dataset::reasoning::ReasoningConfig,
                documentor::Documentor,
                view::RevisionView,
                writer::GraphWriter,
            },
            documentors::vocabulary::AnnotatedTermDocumentor,
        },
        inference_engine::reasoning::RunLimits,
        oxrdf::{GraphName, NamedNode},
        std::{
            collections::{BTreeMap, HashSet},
            num::{NonZeroU32, NonZeroU64},
            sync::Arc,
        },
    };
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("ontology.ttl");
    async_fs_io::write_bytes(
        &source,
        (r#"
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:A> a owl:Class ; rdfs:label "A" ; rdfs:subClassOf <urn:B> .
<urn:B> a owl:Class ; rdfs:label "B" ; rdfs:subClassOf <urn:C> .
<urn:C> a owl:Class ; rdfs:label "C" .
"#)
        .as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new("urn:p", "urn:c", source.clone())?
        .collect(&writer)
        .await?;
    let config = ReasoningConfig::new(
        GraphName::DefaultGraph,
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
    let documentor = AnnotatedTermDocumentor::new(
        dataset.clone(),
        dataset.snapshot_for("urn:p").await?,
        "urn:p",
        NamedNode::new("urn:A")?,
        "en",
        Arc::new(BTreeMap::new()),
        Arc::new(HashSet::new()),
    )?
    .with_source_annotations();
    documentor.document(&writer).await?;
    drop(writer);
    worker.await??;
    async_fs_io::remove_file(source).await?;
    let export = directory.path().join("diagram.nq");
    dataset.export(export.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(export).await?;
    let view = RevisionView::new(
        restored.clone(),
        restored.snapshot_for("urn:p").await?,
    );
    let body = view.text(&documentor.fragment_id(), "body").await?;
    let json = body
        .split("```grapharch-class-diagram\n")
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("no retained diagram"))?
        .split("\n```")
        .next()
        .unwrap();
    let drawing: serde_json::Value = serde_json::from_str(json)?;
    let edges = drawing["diagram"]["edges"].as_array().unwrap();
    let inferred = edges
        .iter()
        .find(|edge| {
            edge["from"]["id"] == "urn:A" && edge["to"]["id"] == "urn:C"
        })
        .unwrap();
    ensure!(
        inferred["inferred"] == true,
        "inferred generalization has no origin: {inferred}"
    );
    let plantuml = drawing["source"].as_str().unwrap();
    ensure!(
        plantuml.contains("..|>") || plantuml.contains(".up.|>"),
        "inferred generalization lost dashed triangle: {plantuml}"
    );
    ensure!(
        plantuml.contains("inferred"),
        "missing visible inference label"
    );
    ensure!(
        drawing["description"]
            .as_str()
            .unwrap()
            .contains("inferred"),
        "missing accessible inference label"
    );
    // An asserted duplicate must become one solid relationship after
    // recomputation.
    let addition = restored.begin("urn:p", "urn:extra", "extra", "r1").await?;
    addition
        .push(vec![oxrdf::Quad::new(
            NamedNode::new("urn:A")?,
            NamedNode::new("http://www.w3.org/2000/01/rdf-schema#subClassOf")?,
            NamedNode::new("urn:C")?,
            GraphName::DefaultGraph,
        )])
        .await?;
    addition.complete().await?;
    ensure!(
        restored.snapshot().await.is_err(),
        "stale inference remained current"
    );
    restored
        .reason_subclasses(
            "urn:p",
            config,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    let (writer, worker) =
        GraphWriter::spawn(restored.clone(), 4, 1024 * 1024)?;
    let documentor = AnnotatedTermDocumentor::new(
        restored.clone(),
        restored.snapshot_for("urn:p").await?,
        "urn:p",
        NamedNode::new("urn:A")?,
        "en",
        Arc::new(BTreeMap::new()),
        Arc::new(HashSet::new()),
    )?
    .with_source_annotations();
    documentor.document(&writer).await?;
    drop(writer);
    worker.await??;
    let view = RevisionView::new(
        restored.clone(),
        restored.snapshot_for("urn:p").await?,
    );
    let body = view.text(&documentor.fragment_id(), "body").await?;
    let json = body
        .split("```grapharch-class-diagram\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    let drawing: serde_json::Value = serde_json::from_str(json)?;
    let duplicate: Vec<_> = drawing["diagram"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| {
            edge["from"]["id"] == "urn:A" && edge["to"]["id"] == "urn:C"
        })
        .collect();
    ensure!(
        duplicate.len() == 1 && duplicate[0]["inferred"] != true,
        "asserted duplicate did not win"
    );
    ensure!(
        !drawing["source"].as_str().unwrap().contains("{inferred}"),
        "asserted duplicate remained dashed"
    );
    Ok(())
}

#[tokio::test]
async fn invalid_reasoning_requests_fail_before_opening_a_store() -> Result<()>
{
    let directory = tempfile::tempdir()?;
    for (index, (profile, rounds, graph)) in [
        ("rdfs", "20", vec!["--default-graph"]),
        ("owl2-rl", "20", vec!["--default-graph"]),
        ("rdfs-core", "20", vec!["--default-graph"]),
        ("rdfs-subclass", "0", vec!["--default-graph"]),
        ("rdfs-subclass", "20", vec![]),
        ("rdfs-subclass", "20", vec![
            "--default-graph",
            "--graph",
            "urn:g",
        ]),
    ]
    .into_iter()
    .enumerate()
    {
        let store = directory.path().join(format!("invalid-{index}"));
        let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["publication", "reason", "--store"])
            .arg(&store)
            .args([
                "--project",
                "urn:p",
                "--profile",
                profile,
                "--rounds",
                rounds,
                "--inferred",
                "100",
                "--matches",
                "10000",
                "--scratch-bytes",
                "1048576",
            ])
            .args(graph)
            .output()
            .await?;
        ensure!(
            !output.status.success(),
            "invalid request succeeded"
        );
        ensure!(!store.exists(), "invalid request opened a store");
    }
    Ok(())
}
