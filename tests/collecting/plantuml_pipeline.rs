//! A PlantUML diagram retained from a deleted source renders into the website
//! and PDF of a restored graph without the PlantUML tool.
#![cfg(unix)]
use {
    anyhow::Result,
    grapharch::registry::renderers::{PublishOutcome, Publisher},
    grapharch_collectors_diagram::plantuml::PlantUmlFile,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        documentor::Documentor,
        file_identity::testing::graph_writer,
        view::RevisionView,
    },
    grapharch_documentors_diagram::PlantUmlDocumentor,
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
};

#[tokio::test]
async fn retained_sources_document_after_deletion_and_svg_renders_without_the_tool()
-> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let source = tempfile::tempdir()?;
    let tool = tempfile::tempdir()?;
    let executable = tool.path().join("recorded-plantuml");
    // Recorded offline protocol fixture; no claim of a real PlantUML
    // invocation.
    async_fs_io::write_bytes(&executable, (r##"#!/bin/sh
if [ "$PLANTUML_SECURITY_PROFILE" != SANDBOX ]; then exit 2; fi
if [ "$1" = -preproc ]; then cat >/dev/null; printf '@startuml\nrecorded-fixture\n@enduml\n'; exit 0; fi
while IFS= read -r line; do
  if [ "$line" = @enduml ]; then
    printf '<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><rect width="110" height="30" fill="#116659"/></svg>GRAPHARCH-PLANTUML-END\n' || exit $?
  fi
done
"##).as_ref()).await?;
    let mut permissions =
        async_fs_io::metadata(&executable).await?.permissions();
    permissions.set_mode(0o755);
    async_fs_io::set_permissions(&executable, permissions).await?;
    async_fs_io::write_bytes(
        source.path().join("diagram.puml"),
        ("@startuml\n!include theme.puml\nclass Example\n@enduml\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("theme.puml"),
        ("skinparam backgroundColor transparent\n").as_ref(),
    )
    .await?;
    let asset = identity("local-image-asset", &[
        "urn:specification:project",
        "diagrams/out/diagram.svg",
    ]);
    let definitions = source.path().join("project.ttl");
    let authored = include_str!("../../examples/specification/project.ttl")
        .replace(
            "A publication is a view",
            "![Source diagram](diagrams/out/diagram.svg)\n\nA publication is \
             a view",
        );
    async_fs_io::write_bytes(&definitions, (format!(r#"{authored}
ex:project ga:collector ex:uml .
ex:uml a ga:CollectorUse; ga:collectorType ga:PlantUmlFileCollector; ga:source "diagram.puml"; ga:destination "diagrams/out/diagram.svg" .
ex:scope ga:include {asset} .
ex:intro-body ga:asset {asset}; ga:reference ex:uml-reference .
ex:uml-reference a ga:ExternalReference; dct:identifier "diagrams/out/diagram.svg"; ga:url "{asset_url}"; ga:asset {asset} .
"#, asset_url=asset.as_str())).as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new(
        "urn:specification:project",
        "urn:uml:definitions",
        definitions,
    )?
    .collect(&writer)
    .await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:specification:project").await?,
    );
    PlantUmlFile::configured(
        "urn:specification:project",
        &NamedNode::new("urn:specification:uml")?,
        "diagram.puml",
        source.path(),
        &view,
    )
    .await?
    .collect(&writer)
    .await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    PlantUmlDocumentor::new(&dataset, "urn:specification:project")
        .with_program(executable.as_os_str())
        .document(&writer)
        .await?;
    let revision = Assembler::new(dataset.clone())
        .assemble("urn:specification:project")
        .await?;
    let plan = TargetPlanner::new(dataset.clone(), revision)
        .resolve(
            "urn:specification:project",
            &NamedNode::new("urn:specification:target")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(tool.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(published) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    assert!(
        tokio::fs::read_to_string(published.typst_source())
            .await?
            .contains("#image(")
    );
    assert!(
        tokio::fs::read(published.pdf().expect("published PDF edition"))
            .await?
            .starts_with(b"%PDF-")
    );
    Ok(())
}
