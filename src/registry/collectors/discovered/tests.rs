use {super::*, grapharch_core::dataset::Dataset};

#[test]
fn every_kind_of_file_has_its_readers() {
    use {PythonCode::*, Reader::*};
    let loose = || Loose(LooseCode::default());
    for (path, python, expected) in [
        ("guide/index.md", Omitted, vec![Page]),
        ("guide/index.mdx", Omitted, vec![Page]),
        ("LICENSE", Omitted, vec![Page]),
        ("LICENSE.txt", Omitted, vec![Page]),
        ("terms.ttl", Omitted, vec![Data, Graph, Download]),
        ("terms.omn", Omitted, vec![Graph]),
        ("berths.csv", Omitted, vec![Data, Table]),
        ("tides.tsv", Omitted, vec![Data, Table]),
        ("depths.parquet", Omitted, vec![Data]),
        ("berth.schema.json", Omitted, vec![Schema]),
        ("berth.proto", Omitted, vec![Schema]),
        ("openapi.yaml", Omitted, vec![Api, Schema]),
        ("src/main.rs", Omitted, vec![Api]),
        ("harbour/models.py", Omitted, vec![Api, Schema]),
        ("harbour/models.py", loose(), vec![
            Api, Schema, Python,
        ]),
        ("harbour/models.py", Omitted, vec![Api, Schema]),
        ("harbour/models.py", Project, vec![Api, Python]),
        ("tools/dredge.py", Omitted, vec![Api]),
        ("tools/dredge.py", loose(), vec![Api, Python]),
        ("scripts/dredge.py", loose(), vec![Api]),
        ("scripts/dredge.py", Project, vec![Api, Python]),
        ("scripts/models.py", loose(), vec![Api, Schema]),
        ("test_dredge.py", loose(), vec![Api]),
        ("queries/berths.rq", Omitted, vec![Query]),
        ("crane.svg", Omitted, vec![Image]),
        ("manual.pdf", Omitted, vec![Pdf]),
        ("robots.txt", Omitted, vec![Download]),
        ("CNAME", Omitted, vec![Download]),
        ("guide/CNAME", Omitted, vec![]),
        ("package.json", Omitted, vec![]),
        ("Makefile", Omitted, vec![]),
    ] {
        assert_eq!(
            Reader::of(Path::new(path), &python),
            expected,
            "{path}"
        );
    }
}

/// A content directory with `files`, and the readers and collectors of each.
async fn collected(
    files: &[(&str, &str)],
    configured: &BTreeMap<String, Vec<CollectorKind>>,
) -> Result<(Dataset, usize)> {
    let root = tempfile::tempdir()?;
    let directory = root.path().canonicalize()?;
    for (name, text) in files {
        std::fs::write(directory.join(name), text)?;
    }
    let names = SourceRoot::enclosing(&directory).await?;
    let project = NamedNode::new("urn:test:project")?;
    let discovered = DiscoveredFiles {
        project: &project,
        root: &directory,
        names: &names,
        python: PythonCode::Omitted,
        configured,
    };
    let mut work = Vec::new();
    for (name, _) in files {
        work.extend(
            discovered
                .collectors(&directory.join(name), |page| {
                    Ok(page.with_default_title())
                })
                .await?,
        );
    }
    let count = work.len();
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        grapharch_core::file_identity::testing::graph_writer(
            dataset.clone(),
            8,
            4 * 1024 * 1024,
        )?;
    let result = grapharch_core::collect_all(work, &writer, 2).await;
    drop(writer);
    worker.await??;
    result?;
    dataset.ensure_ready(project.as_str()).await?;
    Ok((dataset, count))
}

/// The values of `?value` in the statements that match `pattern`.
async fn values(dataset: &Dataset, pattern: &str) -> Result<Vec<String>> {
    let mut rows = dataset
        .select(format!(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> PREFIX sh: \
             <http://www.w3.org/ns/shacl#> SELECT \
             DISTINCT ?value WHERE {{ GRAPH ?g {{ {pattern} }} }} ORDER BY \
             ?value"
        ))
        .await?;
    let mut found = Vec::new(); // bounded: the statements of a small fixture.
    while let Some(row) = rows.next().await? {
        found.push(row["value"].to_string());
    }
    Ok(found)
}

/// The files that are reported as errors because they are not collected.
const FAILED: &str = "?issue sh:sourceConstraintComponent ga:CollectionFailed \
                      ; sh:resultSeverity sh:Violation ; ga:sourceFile ?value";
const BROKEN_IMAGE: &str = "?issue sh:sourceConstraintComponent \
                            ga:InvalidImageSkipped ; sh:resultSeverity \
                            sh:Violation ; ga:sourceFile ?value";

#[tokio::test]
async fn several_readers_of_one_file_keep_their_own_contribution() -> Result<()>
{
    let (dataset, count) = collected(
        &[
            ("index.md", "# Harbour\n"),
            ("berths.csv", "berth,depth\nA1,12\n"),
            ("terms.ttl", "<urn:t:a> a <urn:t:Berth> .\n"),
            ("all.rq", "SELECT * WHERE { ?s ?p ?o }\n"),
        ],
        &BTreeMap::new(),
    )
    .await?;
    assert_eq!(count, 7);
    assert_eq!(
        values(&dataset, FAILED).await?,
        Vec::<String>::new()
    );
    assert_eq!(
        values(&dataset, "?file ga:distributionPath ?value").await?,
        ["\"berths.csv\"", "\"terms.ttl\""],
        "the data files"
    );
    assert_eq!(
        values(&dataset, "<urn:t:a> a ?value").await?,
        ["<urn:t:Berth>"],
        "the graph"
    );
    assert_eq!(
        values(
            &dataset,
            "?asset a ga:TextAsset ; ga:route ?value"
        )
        .await?,
        ["\"terms.ttl\""],
        "the download"
    );
    Ok(())
}

#[tokio::test]
async fn a_large_turtle_file_has_no_download() -> Result<()> {
    let large = format!(
        "# {}\n<urn:t:a> a <urn:t:Berth> .\n",
        "x".repeat(usize::try_from(MAX_AUTHORED_BYTES)?)
    );
    let (dataset, count) =
        collected(&[("terms.ttl", &large)], &BTreeMap::new()).await?;
    assert_eq!(count, 2);
    assert_eq!(
        values(&dataset, FAILED).await?,
        Vec::<String>::new()
    );
    Ok(())
}

#[tokio::test]
async fn a_file_that_cannot_be_read_is_an_error_that_names_it() -> Result<()> {
    let large = "x".repeat(usize::try_from(MAX_AUTHORED_BYTES)? + 1);
    let (dataset, count) = collected(
        &[
            ("crane.png", "no image"),
            ("tides.txt", &large),
            ("index.md", "# Harbour\n"),
        ],
        &BTreeMap::new(),
    )
    .await?;
    assert_eq!(count, 3);
    for (pattern, name) in
        [(FAILED, "tides.txt\""), (BROKEN_IMAGE, "crane.png\"")]
    {
        let files = values(&dataset, pattern).await?;
        assert_eq!(files.len(), 1, "{name}: {files:?}");
        assert!(files[0].ends_with(name), "{files:?}");
    }
    Ok(())
}

#[tokio::test]
async fn a_configured_collector_is_not_repeated() -> Result<()> {
    let (dataset, count) = collected(
        &[("terms.ttl", "<urn:t:a> a <urn:t:Berth> .\n")],
        &BTreeMap::from([("terms.ttl".to_owned(), vec![
            CollectorKind::RdfFile,
        ])]),
    )
    .await?;
    assert_eq!(
        count, 2,
        "the data file and the download are left"
    );
    assert_eq!(
        values(&dataset, "<urn:t:a> a ?value").await?,
        Vec::<String>::new()
    );
    Ok(())
}
