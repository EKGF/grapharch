use {
    grapharch_collectors_markdown::{MarkdownFile, SparqlFile},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        source_file::SourceRoot,
        writer::GraphWriter,
    },
    oxigraph::model::{GraphName, Literal, NamedNode, Quad},
};

#[tokio::test]
async fn markdown_frontmatter_is_normalized_and_repeated_collection_is_unchanged()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("intro.md");
    async_fs_io::write_bytes(
        &path,
        ("---\ntitle: Introduction\ngrapharch:\n  subject: \
          urn:domain:ontology\n---\n# Introduction\n\nShared prose.\n")
            .as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let collector =
        MarkdownFile::new("urn:project:test", "urn:collector:markdown", path)?;
    collector.collect(&writer).await?;
    let before = dataset.snapshot().await?;
    collector.collect(&writer).await?;
    assert_eq!(before, dataset.snapshot().await?);
    assert!(
        dataset
            .contains(
                &before,
                Quad::new(
                    collector.fragment_id(),
                    NamedNode::new(
                        "https://ekgf.org/ontology/grapharch#subject"
                    )?,
                    NamedNode::new("urn:domain:ontology")?,
                    GraphName::DefaultGraph
                )
            )
            .await?
    );
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn malformed_rdf_does_not_publish_a_partial_contribution()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("ontology.ttl");
    async_fs_io::write_bytes(
        &path,
        ("<urn:a> <urn:b> <urn:c> .\n<broken").as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    assert!(
        RdfFile::new("urn:project:test", "urn:collector:rdf", path)?
            .collect(&writer)
            .await
            .is_err()
    );
    assert_eq!(dataset.active_count().await?, 0);
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn sparql_is_documented_and_never_executed() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("danger.rq");
    let query = "# grapharch:subject urn:domain:example\nDROP ALL";
    async_fs_io::write_bytes(&path, (query).as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let collector =
        SparqlFile::new("urn:project:test", "urn:collector:sparql", path)?;
    collector.collect(&writer).await?;
    let snapshot = dataset.snapshot().await?;
    assert!(
        dataset
            .contains(
                &snapshot,
                Quad::new(
                    collector.fragment_id(),
                    NamedNode::new("https://ekgf.org/ontology/grapharch#body")?,
                    Literal::new_simple_literal(query),
                    GraphName::DefaultGraph
                )
            )
            .await?
    );
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn anonymous_rdf_nodes_are_stable_across_recollection()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("anonymous.ttl");
    async_fs_io::write_bytes(
        &path,
        ("<urn:a> <urn:b> [ <urn:label> \"anonymous\" ] .").as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let collector =
        RdfFile::new("urn:project:test", "urn:collector:rdf", path)?;
    collector.collect(&writer).await?;
    let first = dataset.snapshot().await?;
    collector.collect(&writer).await?;
    assert_eq!(first, dataset.snapshot().await?);
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn equivalent_frontmatter_and_sparql_hints_select_the_same_subject()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let md = dir.path().join("intro.md");
    let rq = dir.path().join("query.rq");
    async_fs_io::write_bytes(
        &md,
        ("---\ngrapharch:\n  subject: urn:domain:shared\n---\nDescription.")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        &rq,
        ("# grapharch:subject urn:domain:shared\nSELECT * WHERE { ?s ?p ?o }")
            .as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let markdown =
        MarkdownFile::new("urn:project:test", "urn:collector:md", md)?;
    let sparql = SparqlFile::new("urn:project:test", "urn:collector:rq", rq)?;
    markdown.collect(&writer).await?;
    sparql.collect(&writer).await?;
    let snapshot = dataset.snapshot().await?;
    for fragment in [markdown.fragment_id(), sparql.fragment_id()] {
        assert!(
            dataset
                .contains(
                    &snapshot,
                    Quad::new(
                        fragment,
                        NamedNode::new(
                            "https://ekgf.org/ontology/grapharch#subject"
                        )?,
                        NamedNode::new("urn:domain:shared")?,
                        GraphName::DefaultGraph
                    )
                )
                .await?
        );
    }
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn rdf_chunks_split_on_bytes_as_well_as_quad_count() -> anyhow::Result<()>
{
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("large-literals.nt");
    let literal = "x".repeat(600 * 1024);
    async_fs_io::write_bytes(
        &path,
        (format!(
            "<urn:a> <urn:p> \"{literal}\" .\n<urn:b> <urn:p> \"{literal}\" ."
        ))
        .as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    RdfFile::new("urn:project", "urn:collector", path)?
        .collect(&writer)
        .await?;
    assert_eq!(dataset.active_count().await?, 2);
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn invalid_edit_is_recorded_even_when_parsing_fails_before_any_output()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("intro.md");
    async_fs_io::write_bytes(&path, ("Initial valid content.").as_ref())
        .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let collector =
        MarkdownFile::new("urn:project", "urn:collector", path.clone())?;
    collector.collect(&writer).await?;
    let before = dataset.snapshot().await?;
    async_fs_io::write_bytes(
        &path,
        ("---\ngrapharch: [broken\n---\nContent.").as_ref(),
    )
    .await?;
    assert!(collector.collect(&writer).await.is_err());
    assert!(dataset.ensure_ready("urn:project").await.is_err());
    assert_eq!(before, dataset.snapshot().await?);
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn blank_node_identity_is_isolated_by_project() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("blank.ttl");
    async_fs_io::write_bytes(
        &path,
        ("[] <urn:predicate> \"value\" .").as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    for project in ["urn:project:a", "urn:project:b"] {
        RdfFile::new(project, "urn:collector:shared", path.clone())?
            .collect(&writer)
            .await?;
    }
    let snapshot = dataset.snapshot().await?;
    let pattern = Dataset::logical_pattern(
        &snapshot,
        "?subject <urn:predicate> \"value\"",
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?subject WHERE {{ {pattern} }}"
        ))
        .await?;
    let mut count = 0;
    while rows.next().await?.is_some() {
        count += 1;
    }
    assert_eq!(count, 2);
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn rdf_resolves_relative_references_the_same_in_every_checkout()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let mut snapshots = Vec::new();
    for checkout in ["first", "second"] {
        let root = dir.path().join(checkout);
        let path = root.join("vocabulary").join("source.ttl");
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, "<#subject> <urn:predicate> <#object> .")?;
        RdfFile::new(
            "urn:project",
            "urn:collector",
            SourceRoot::enclosing(&root).await?.file(path),
        )?
        .collect(&writer)
        .await?;
        snapshots.push(dataset.snapshot().await?);
    }
    assert_eq!(snapshots[0], snapshots[1]);
    assert_eq!(dataset.active_count().await?, 1);
    drop(writer);
    worker.await??;
    let mut rows = dataset
        .select(
            "SELECT ?subject WHERE {GRAPH ?g {?subject <urn:predicate> \
             ?object}}"
                .into(),
        )
        .await?;
    assert_eq!(
        rows.next().await?.unwrap()["subject"].to_string(),
        "<grapharch-source:/vocabulary/source.ttl#subject>"
    );
    Ok(())
}

#[tokio::test]
async fn fibo_modules_are_normalized_without_reclassifying_arbitrary_parts()
-> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("modules.ttl");
    std::fs::write(
        &path,
        r#"
@prefix dct:<http://purl.org/dc/terms/> .
@prefix av:<https://spec.edmcouncil.org/fibo/ontology/FND/Utilities/AnnotationVocabulary/> .
<urn:module> dct:hasPart <urn:ontology>, <urn:second-ontology> ; a av:Module, <https://ekgf.org/ontology/grapharch#OntologyModule> .
<urn:unrelated> dct:hasPart <urn:other> .
"#,
    )?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 2, 1024 * 1024)?;
    let collector = RdfFile::new("urn:project", "urn:collector", path)?;
    collector.collect(&writer).await?;
    let snapshot = dataset.snapshot().await?;
    for (subject, predicate, object, expected) in [
        (
            "urn:module",
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
            "https://ekgf.org/ontology/grapharch#OntologyModule",
            true,
        ),
        (
            "urn:module",
            "https://ekgf.org/ontology/grapharch#moduleMember",
            "urn:ontology",
            true,
        ),
        (
            "urn:unrelated",
            "https://ekgf.org/ontology/grapharch#moduleMember",
            "urn:other",
            false,
        ),
        (
            "urn:module",
            "http://purl.org/dc/terms/hasPart",
            "urn:ontology",
            true,
        ),
    ] {
        assert_eq!(
            dataset
                .contains(
                    &snapshot,
                    Quad::new(
                        NamedNode::new(subject)?,
                        NamedNode::new(predicate)?,
                        NamedNode::new(object)?,
                        GraphName::DefaultGraph
                    )
                )
                .await?,
            expected
        );
    }
    collector.collect(&writer).await?;
    assert_eq!(
        snapshot,
        dataset.snapshot().await?,
        "module hint normalization must be deterministic and idempotent"
    );
    drop(writer);
    worker.await??;
    Ok(())
}
