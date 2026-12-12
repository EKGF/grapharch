use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::{dataset::Dataset, writer::GraphWriter},
        planner::{assembly::Assembler, plan::TargetPlanner},
        renderers::registry::{PublishOutcome, Publisher},
    },
    oxrdf::NamedNode,
};
#[tokio::test]
async fn image_alternatives_survive_source_removal_and_print_selects_light()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    for (name, color) in [("light.svg", "blue"), ("dark.svg", "red")] {
        async_fs_io::write_bytes(source.path().join(name), (format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><rect width="120" height="60" fill="{color}"/></svg>"#)).as_ref()).await?;
    }
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("# Image alternatives\n\n![Light model](light.svg \"Original \
          title\"){.only-light}\n\n![Dark \
          model](dark.svg){.only-dark}\n\nRetained explanation.")
            .as_ref(),
    )
    .await?;
    let config = source.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:target <urn:t>,<urn:pdf>. <urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site". <urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" . <urn:pdf> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:grapharch:example-authority>;ga:destination "pdf". <urn:s> a ga:Scope. <urn:f> a ga:Profile."#).as_ref()).await?;
    let built =
        website::collect(source.path(), &config, "urn:p", "urn:t", 2).await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:p")
        .await?;
    let pdf = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve("urn:p", &NamedNode::new("urn:pdf")?, &writer)
        .await?;
    drop(writer);
    worker.await??;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("HTML failed")
    };
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    assert!(html.contains("Light model"));
    assert!(html.contains("Dark model"));
    assert!(html.contains("data-image-scheme=\"light\""));
    assert!(html.contains("data-image-scheme=\"dark\""));
    assert!(html.contains("title=\"Original title\""));
    assert!(!html.contains("grapharch:image"));
    let PublishOutcome::Published(pdf) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&pdf, output.path())
        .await?
    else {
        panic!("PDF failed")
    };
    let typst = tokio::fs::read_to_string(pdf.typst_source()).await?;
    assert!(typst.contains("Light model"));
    assert!(!typst.contains("Dark model"));
    assert!(typst.contains("Retained explanation"));
    if std::env::var_os("GRAPHARCH_IMAGE_VARIANT_PREVIEW").is_some() {
        async_fs_io::ensure_dir("output/image-variants").await?;
        for file in &site.manifest.files {
            let destination =
                std::path::Path::new("output/image-variants").join(file);
            if let Some(parent) = destination.parent() {
                async_fs_io::ensure_dir(parent).await?;
            }
            async_fs_io::copy(site.directory.join(file), destination).await?;
        }
        async_fs_io::copy(
            pdf.pdf().expect("published PDF edition"),
            "output/image-variants/document.pdf",
        )
        .await?;
    }
    Ok(())
}
