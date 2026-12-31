use {
    grapharch::registry::renderers::{PublishOutcome, Publisher},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        file_identity::testing::graph_writer,
        pdf_name::Edition,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
};

const PROJECT: &str = "urn:specification:project";

/// A validation result of the project's own, and a resource in two classes
/// that exclude each other.
const FACTS: &str = r#"
@prefix ex: <urn:checked:> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .

ex:documented a sh:ValidationResult ;
    sh:resultSeverity sh:Violation ;
    sh:focusNode ex:elsewhere ;
    sh:sourceConstraintComponent ex:Component ;
    sh:resultMessage "A result that this project documents." .

ex:Cat a owl:Class ; owl:disjointWith ex:Dog .
ex:Dog a owl:Class .
ex:felix a ex:Cat , ex:Dog .
"#;

#[tokio::test]
async fn a_build_reports_what_the_engine_finds_and_not_what_a_source_documents()
-> anyhow::Result<()> {
    let source = tempfile::tempdir()?;
    let project = source.path().join("project.ttl");
    let facts = source.path().join("facts.ttl");
    async_fs_io::write_bytes(
        &project,
        include_bytes!("../../examples/specification/project.ttl"),
    )
    .await?;
    async_fs_io::write_bytes(&facts, FACTS.as_bytes()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 8, 4 * 1024 * 1024)?;
    for (id, path) in [
        ("urn:checked:project", project),
        ("urn:checked:facts", facts),
    ] {
        RdfFile::new(PROJECT, id, path)?.collect(&writer).await?;
    }
    let revision = Assembler::new(dataset.clone()).assemble(PROJECT).await?;
    let plan = TargetPlanner::new(dataset.clone(), revision)
        .resolve(
            PROJECT,
            &NamedNode::new("urn:specification:target")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let issues = &publication.manifest.diagnostics;
    let found: Vec<_> = issues
        .iter()
        .filter(|issue| issue.code == "data-quality:MemberOfDisjointClasses")
        .collect();
    assert_eq!(
        found.len(),
        1,
        "one resource contradicts itself: {issues:?}"
    );
    assert!(
        !issues.iter().any(|issue| {
            issue.message.contains("that this project documents")
        }),
        "a documented result is content: {issues:?}"
    );
    Ok(())
}
