//! Every RDF syntax the RDF Collector Suite reads through the Legra codecs
//! contributes the same statements as the Turtle original.
use {
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
    },
    oxigraph::model::{GraphName, Literal, NamedNode, Quad},
    std::path::PathBuf,
};

const FIXTURES: &str = "tests/fixtures/ontology-formats";

/// The statements one fixture file contributes.
async fn collect(file: &str) -> anyhow::Result<(u64, bool)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(file);
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
    RdfFile::new("urn:project:test", "urn:collector:rdf", path)?
        .as_content()
        .collect(&writer)
        .await?;
    let snapshot = dataset.snapshot().await?;
    let pizza_label = |graph: GraphName| {
        Quad::new(
            NamedNode::new_unchecked("https://example.org/pizza#Pizza"),
            NamedNode::new_unchecked(
                "http://www.w3.org/2000/01/rdf-schema#label",
            ),
            Literal::new_language_tagged_literal_unchecked("Pizza", "en"),
            graph,
        )
    };
    let labelled = dataset
        .contains(&snapshot, pizza_label(GraphName::DefaultGraph))
        .await? ||
        dataset
            .contains(
                &snapshot,
                pizza_label(
                    NamedNode::new_unchecked("https://example.org/pizza")
                        .into(),
                ),
            )
            .await?;
    let count = dataset.active_count().await?;
    drop(writer);
    worker.await??;
    Ok((count, labelled))
}

#[tokio::test]
async fn every_syntax_contributes_the_turtle_statements() -> anyhow::Result<()>
{
    let (expected, labelled) = collect("pizza.ttl").await?;
    assert!(labelled);
    for file in [
        "pizza.nt",
        "pizza.nq",
        "pizza.trig",
        "pizza.rdf",
        "pizza.owl",
        "pizza.jsonld",
        "pizza.n3",
    ] {
        let (count, labelled) = collect(file).await?;
        assert_eq!(count, expected, "{file} statement count");
        assert!(labelled, "{file} lacks the Pizza label");
    }
    Ok(())
}

#[tokio::test]
async fn an_owl_syntax_is_refused_by_the_rdf_collector() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("ontology.ofn");
    async_fs_io::write_bytes(
        &path,
        b"Ontology(<https://example.org/o>)\n".as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
    let error = RdfFile::new("urn:project:test", "urn:collector:rdf", path)?
        .collect(&writer)
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("OWL Collector Suite"),
        "{error:#}"
    );
    drop(writer);
    worker.await??;
    Ok(())
}
