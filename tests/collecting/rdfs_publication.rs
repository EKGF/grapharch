//! Reasoning must retain its result and provenance in the KG.
use {
    anyhow::{Result, ensure},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
    },
    grapharch_planner::assembly::Assembler,
    oxrdf::GraphName,
};

#[tokio::test]
async fn reasoning_survives_source_removal_export_and_restore() -> Result<()> {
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
    let dataset = Dataset::open(store.clone()).await?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new("urn:p", "urn:c", source.clone())?
        .collect(&writer)
        .await?;
    drop(writer);
    worker.await??;
    dataset
        .reason_subclasses(
            "urn:p",
            GraphName::DefaultGraph,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    async_fs_io::remove_file(source).await?;
    Assembler::new(dataset.clone()).assemble("urn:p").await?;
    drop(dataset);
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
        grapharch_core::{documentor::Documentor, view::RevisionView},
        grapharch_documentors_vocabulary::AnnotatedTermDocumentor,
        oxrdf::NamedNode,
        std::{
            collections::{BTreeMap, HashSet},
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
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new("urn:p", "urn:c", source.clone())?
        .collect(&writer)
        .await?;
    dataset
        .reason_subclasses(
            "urn:p",
            GraphName::DefaultGraph,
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
            GraphName::DefaultGraph,
            tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    let (writer, worker) = graph_writer(restored.clone(), 4, 1024 * 1024)?;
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
