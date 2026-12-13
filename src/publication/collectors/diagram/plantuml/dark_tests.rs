use {
    super::*,
    crate::publication::{
        collectors::rdf::RdfFile,
        core::{dataset::Dataset, writer::GraphWriter},
    },
};

/// `build_plantuml`'s `theme_enabled` writes `<name>_dark.svg` from the same
/// source with the dark theme include: both renditions are retained, each
/// with its own predeclared asset.
#[tokio::test]
async fn a_dark_rendition_replaces_the_light_theme_include() -> Result<()> {
    let root = tempfile::tempdir()?;
    async_fs_io::ensure_dir(root.path().join("docs/themes")).await?;
    async_fs_io::write_bytes(
        root.path().join("docs/diagram.puml"),
        ("@startuml\n!include themes/light.puml\nclass A\n@enduml\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("docs/themes/light.puml"),
        ("' LIGHT\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("docs/themes/dark.puml"),
        ("' DARK\n").as_ref(),
    )
    .await?;
    let definitions = root.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:uml:project> a ga:Project; ga:contentSource "docs"; ga:collector <urn:uml:collector> .
<urn:uml:collector> a ga:CollectorUse; ga:collectorType ga:PlantUmlFileCollector; ga:source "docs/diagram.puml"; ga:destination "docs/out/diagram.svg"; ga:darkDestination "docs/out/diagram_dark.svg"; ga:lightThemeInclude "docs/themes/light.puml"; ga:darkThemeInclude "docs/themes/dark.puml" ."#).as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new(
        "urn:uml:project",
        "urn:uml:definitions",
        definitions,
    )?
    .collect(&writer)
    .await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:uml:project").await?,
    );
    let map =
        crate::publication::collectors::support::diagram_bindings::bindings(
            &view,
            "urn:uml:project",
            root.path(),
            &root.path().join("docs"),
        )
        .await?;
    assert_eq!(map.len(), 2);
    PlantUmlFile::configured(
        "urn:uml:project",
        &NamedNode::new("urn:uml:collector")?,
        "docs/diagram.puml",
        root.path(),
        &view,
    )
    .await?
    .collect(&writer)
    .await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for("urn:uml:project").await?,
    );
    let light = identity("plantuml-source", &[
        "urn:uml:project",
        "docs/diagram.puml",
    ]);
    let dark = identity("plantuml-source", &[
        "urn:uml:project",
        "docs/diagram.puml",
        "dark",
    ]);
    let light_body = view.text(&light, "body").await?;
    let dark_body = view.text(&dark, "body").await?;
    assert!(light_body.contains("LIGHT") && !light_body.contains("DARK"));
    assert!(dark_body.contains("DARK") && !dark_body.contains("LIGHT"));
    assert_eq!(
        view.text(&dark, "route").await?,
        "out/diagram_dark.svg"
    );
    assert_eq!(
        view.node(&dark, "asset").await?,
        map["out/diagram_dark.svg"]
    );
    drop(writer);
    worker.await??;
    Ok(())
}
