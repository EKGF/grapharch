//! Retain Triplify metadata as a source-scoped GraphArch contribution.

use {
    anyhow::{Result, ensure},
    grapharch::publication::core::dataset::Dataset,
    oxrdf::NamedNode,
    std::path::Path,
    tokio::{fs, process::Command},
};

const PROJECT: &str = "urn:test:tabular-project";
const COLLECTOR: &str = "urn:test:tabular-collector";

async fn collect(store: &Path, file: &Path, url: &str) -> Result<()> {
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "collect", "--store"])
        .arg(store)
        .args([
            "--kind",
            "tabular",
            "--project",
            PROJECT,
            "--collector",
            COLLECTOR,
            "--source-url",
            url,
            "--source",
        ])
        .arg(file)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

async fn values(
    dataset: &Dataset,
    snapshot: &NamedNode,
    predicate: &str,
) -> Result<Vec<String>> {
    let pattern = Dataset::logical_pattern(
        snapshot,
        &format!("?subject <{predicate}> ?value"),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT ?value WHERE {{ {pattern} }} ORDER BY ?value LIMIT 20"
        ))
        .await?;
    let mut values = Vec::new(); // bounded by query limit.
    while let Some(row) = rows.next().await? {
        values.push(row["value"].to_string());
    }
    Ok(values)
}

#[tokio::test]
async fn retains_distinct_sightings_and_replaces_one_observed_revision()
-> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = temp.path().join("store");
    let first = temp.path().join("first.csv");
    let second = temp.path().join("second.csv");
    let urls = [
        "https://example.org/one/blob/abc/first.csv",
        "https://example.org/two/blob/def/second.csv",
    ];
    let bytes = b"id,category\n1,private value\n";
    fs::write(&first, bytes).await?;
    fs::write(&second, bytes).await?;
    collect(&store, &first, urls[0]).await?;
    collect(&store, &second, urls[1]).await?;

    let dataset = Dataset::open(store.clone()).await?;
    let original = dataset.snapshot().await?;
    assert_eq!(
        values(
            &dataset,
            &original,
            "http://www.w3.org/ns/dcat#downloadURL"
        )
        .await?,
        urls.map(|url| format!("<{url}>"))
    );
    let labels = "http://www.w3.org/2000/01/rdf-schema#label";
    assert_eq!(values(&dataset, &original, labels).await?, [
        "\"category\"",
        "\"category\"",
        "\"id\"",
        "\"id\""
    ]);
    assert!(
        values(
            &dataset,
            &original,
            "https://ekgf.org/ontology/raw#literalValue"
        )
        .await?
        .is_empty()
    );
    drop(dataset);

    // An oversized source header must not replace a completed contribution.
    fs::write(&first, vec![b'x'; 1024 * 1024 + 1]).await?;
    let rejected = collect(&store, &first, urls[0]).await.unwrap_err();
    assert!(rejected.to_string().contains("header exceeds"));
    let dataset = Dataset::open(store.clone()).await?;
    let after_failure = dataset.snapshot().await?;
    assert_eq!(values(&dataset, &after_failure, labels).await?, [
        "\"category\"",
        "\"category\"",
        "\"id\"",
        "\"id\""
    ]);
    drop(dataset);

    fs::write(&first, b"id,product_category\n2,secret\n").await?;
    collect(&store, &first, urls[0]).await?;
    let dataset = Dataset::open(store).await?;
    let current = dataset.snapshot().await?;
    assert_ne!(current, original);
    assert_eq!(values(&dataset, &current, labels).await?, [
        "\"category\"",
        "\"id\"",
        "\"id\"",
        "\"product_category\""
    ]);
    assert_eq!(values(&dataset, &original, labels).await?, [
        "\"category\"",
        "\"category\"",
        "\"id\"",
        "\"id\""
    ]);
    Ok(())
}
