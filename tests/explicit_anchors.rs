use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::{dataset::Dataset, writer::GraphWriter},
        planner::{assembly::Assembler, plan::TargetPlanner},
        renderers::registry::{PublishOutcome, Publisher},
    },
};

#[tokio::test]
async fn explicit_anchors_survive_source_deletion_inside_tabs() -> Result<()> {
    let input = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        input.path().join("index.md"),
        ("# Home\n\n[Ontology](detail.md#ontology)\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        input.path().join("detail.md"),
        ("---\ngrapharch:\n  fragment: urn:detail\n---\n# Detail\n\n=== \
          \"Overview\"\n\n    Ordinary prose.\n\n=== \"Ontology\"\n\n    \
          <span id=\"ontology\"></span>\n\n    Semantic definition.\n\n    \
          [Return](#ontology)\n")
            .as_ref(),
    )
    .await?;
    let config = input.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:target <urn:t>,<urn:pdf>. <urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site". <urn:s> a ga:Scope. <urn:f> a ga:Profile. <urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" . <urn:pdf> a ga:Target;ga:scope <urn:ps>;ga:profile <urn:pf>;ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:grapharch:example-authority>;ga:destination "pdf". <urn:ps> a ga:Scope;ga:include <urn:detail>. <urn:pf> a ga:Profile;ga:placement <urn:placement>. <urn:placement> a ga:Placement;ga:component <urn:component>;ga:order 1. <urn:component> a ga:Component;ga:fragment <urn:detail>."#).as_ref()).await?;
    let built =
        website::collect(input.path(), &config, "urn:p", "urn:t", 2).await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:p")
        .await?;
    let pdf_plan = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve(
            "urn:p",
            &oxrdf::NamedNode::new("urn:pdf")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(input.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored.clone())
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("site failed")
    };
    let home =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    // The anchor lives in the "Ontology" tab, which is published at its own
    // child URL (#399); a link to the anchor opens that tab's page (#402).
    let detail = tokio::fs::read_to_string(
        site.directory.join("detail/ontology/index.html"),
    )
    .await?;
    assert!(
        home.contains("href=\"detail/ontology/\""),
        "{home}"
    );
    assert_eq!(
        detail.matches("id=\"ontology\"").count(),
        1,
        "{detail}"
    );
    // A link to the anchor from inside its own tab names the tab's URL.
    assert!(
        detail.contains("<a href=\"../../detail/ontology/\">Return</a>"),
        "{detail}"
    );
    assert!(!detail.contains("urn:grapharch:anchor:"));
    let PublishOutcome::Published(pdf) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&pdf_plan, output.path())
        .await?
    else {
        panic!("pdf failed")
    };
    assert!(pdf.pdf().expect("published PDF edition").exists());
    Ok(())
}
