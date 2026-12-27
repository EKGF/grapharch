#[path = "support/definitions.rs"]
mod definitions;

use {
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
    },
    grapharch_planner::assembly::Assembler,
    oxrdf::NamedNode,
};

#[tokio::test]
async fn validated_revision_is_repeatable_and_other_projects_are_isolated()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let project = "urn:example:ontology-project";
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new(
        project,
        "urn:collector:definitions",
        "tests/fixtures/publication/projects.ttl",
    )?
    .collect(&writer)
    .await?;
    let assembler = Assembler::new(dataset.clone());
    let first = assembler.assemble(project).await?;
    assert_eq!(first, assembler.assemble(project).await?);
    let dir = tempfile::tempdir()?;
    let bad = dir.path().join("unrelated.ttl");
    async_fs_io::write_bytes(
        &bad,
        ("<urn:broken> a <https://ekgf.org/ontology/grapharch#Target> .")
            .as_ref(),
    )
    .await?;
    RdfFile::new("urn:unrelated", "urn:collector:bad", bad)?
        .collect(&writer)
        .await?;
    assert_eq!(first, assembler.assemble(project).await?);
    assert_eq!(Some(first), assembler.current(project).await?);
    drop(writer);
    worker.await??;
    Ok(())
}

#[tokio::test]
async fn invalid_update_preserves_last_valid_revision_and_historical_content()
-> anyhow::Result<()> {
    let dataset = Dataset::memory()?;
    let project = "urn:example:ontology-project";
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("project.ttl");
    let source = include_str!("fixtures/publication/projects.ttl");
    async_fs_io::write_bytes(&path, (source).as_ref()).await?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    let collector =
        RdfFile::new(project, "urn:collector:definitions", path.clone())?;
    collector.collect(&writer).await?;
    let assembler = Assembler::new(dataset.clone());
    let valid = assembler.assemble(project).await?;
    async_fs_io::write_bytes(
        &path,
        (definitions::remove_property(
            source,
            "urn:example:spec",
            "https://ekgf.org/ontology/grapharch#scope",
        )
        .await?)
            .as_ref(),
    )
    .await?;
    collector.collect(&writer).await?;
    assert!(assembler.assemble(project).await.is_err());
    assert_eq!(
        Some(valid.clone()),
        assembler.current(project).await?
    );
    assert!(assembler.require_validated(project, &valid).await.is_ok());
    assert!(
        assembler
            .require_validated("urn:another", &valid)
            .await
            .is_err()
    );
    assert!(
        assembler
            .require_validated(project, &NamedNode::new("urn:missing")?)
            .await
            .is_err()
    );
    drop(writer);
    worker.await??;
    Ok(())
}
