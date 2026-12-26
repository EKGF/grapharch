use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::{dataset::Dataset, writer::GraphWriter},
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
};
#[tokio::test]
async fn authored_topology_survives_source_removal_without_duplicate_pages()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("docs/use-case/customer"))
        .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Catalog\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/use-case/customer/index.md"),
        ("---\ntitle: Customer\nsummary: 'A **source-owned** \
          summary.'\nis-part-of: []\n---\n\nUnique canonical customer \
          prose.\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/use-case/customer/identity.md"),
        ("---\ntitle: Identity\nsummary: 'Verify identity.'\nis-part-of: \
          ['..']\nis-used-in: []\n---\n\n# Verify identity\n\nUnique \
          canonical identity prose.\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/use-case/evidence.md"),
        ("---\ntitle: Evidence\nsummary: Reusable source \
          evidence.\nis-part-of: []\nis-used-in: \
          ['/customer']\n---\n\nCanonical evidence prose.\n")
            .as_ref(),
    )
    .await?;
    let definitions = source.path().join("grapharch.ttl");
    async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:contentSource "docs";ga:collector <urn:cases>;ga:target <urn:t>, <urn:pdf>. <urn:grapharch:example-authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; <https://ekgf.org/ontology/grapharch#slug> "example" . <urn:pdf> a ga:Target;ga:renderer <https://ekgf.org/ontology/grapharch#TypstRenderer> ; <https://ekgf.org/ontology/grapharch#documentType> <https://ekgf.org/ontology/grapharch#SpecificationDocument> ; <https://ekgf.org/ontology/grapharch#slug> "pdf" ; <https://ekgf.org/ontology/grapharch#publisher> <urn:grapharch:example-authority>;ga:destination "pdf";ga:scope <urn:s>;ga:profile <urn:f>. <urn:cases> a ga:CollectorUse;ga:collectorType ga:AuthoredUseCasesCollector;ga:source "docs/use-case". <urn:t> a ga:Target;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site";ga:scope <urn:s>;ga:profile <urn:f>. <urn:s> a ga:Scope. <urn:f> a ga:Profile."#).as_ref()).await?;
    let built =
        website::collect(source.path(), &definitions, "urn:p", "urn:t", 2)
            .await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:p")
        .await?;
    let pdf_plan = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve("urn:p", &NamedNode::new("urn:pdf")?, &writer)
        .await?;
    drop(writer);
    worker.await??;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored.clone())
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("website failed")
    };
    let customer = tokio::fs::read_to_string(
        site.directory.join("use-case/customer/index.html"),
    )
    .await?;
    let identity = tokio::fs::read_to_string(
        site.directory.join("use-case/customer/identity/index.html"),
    )
    .await?;
    assert_eq!(
        customer.matches("Unique canonical customer prose.").count(),
        1
    );
    assert_eq!(
        identity.matches("Unique canonical identity prose.").count(),
        1
    );
    assert!(customer.contains(
        "<h2 id=\"use-case-relationships\">Use-case relationships</h2>"
    ));
    for (page, prose) in [
        (&customer, "Unique canonical customer prose."),
        (&identity, "Unique canonical identity prose."),
    ] {
        let article = page.split_once("<article>").expect("use-case article").1;
        let after_title =
            article.split_once("</h1>").expect("use-case title").1;
        assert!(
            after_title
                .trim_start()
                .starts_with("<div class=\"page-lead-diagram\""),
            "the interactive use-case diagram should follow the title directly"
        );
        assert!(
            after_title.find("page-lead-diagram").unwrap() <
                after_title.find(prose).unwrap()
        );
        assert_eq!(
            article.matches("class=\"interactive-svg\"").count(),
            1
        );
    }
    assert!(
        customer.contains("<object class=\"interactive-svg\""),
        "native use-case diagram must retain clickable node labels"
    );
    let projected = site
        .manifest
        .files
        .iter()
        .find(|path| path.starts_with("assets/interactive-"))
        .expect("retained projected diagram");
    let svg = tokio::fs::read_to_string(site.directory.join(projected)).await?;
    assert!(svg.contains("target=\"_top\""));
    assert!(
        svg.contains("prefers-color-scheme: dark"),
        "native interactive labels need an authored dark palette"
    );
    assert!(svg.contains("../use-case/customer/"));
    assert!(identity.contains("Ownership parent"));
    assert!(
        identity.contains("../../../use-case/customer/#use-case-relationships"),
        "{}",
        identity
            .split("Ownership parent")
            .nth(1)
            .unwrap_or("missing parent")
            .chars()
            .take(700)
            .collect::<String>()
    );
    assert!(customer.contains("source-owned"));
    assert!(customer.contains("Reused components"));
    assert!(customer.contains("Evidence"));
    assert!(
        site.manifest
            .files
            .iter()
            .any(|file| file.ends_with(".svg"))
    );
    let PublishOutcome::Published(pdf) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&pdf_plan, output.path())
        .await?
    else {
        panic!("PDF failed")
    };
    let typst = tokio::fs::read_to_string(pdf.typst_source()).await?;
    assert!(typst.contains("Unique canonical customer prose."));
    assert!(typst.contains("Use-case relationships"));
    assert!(
        async_fs_io::metadata(pdf.pdf().expect("published PDF edition"))
            .await?
            .len() >
            1000
    );
    Ok(())
}

/// How many files the website of `cases` authored use cases has, and the
/// solutions that its queries produce while it is rendered.
async fn rendered_cases(cases: usize) -> Result<(usize, u64)> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(source.path().join("cases")).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("# Catalog").as_ref(),
    )
    .await?;
    for index in 0..cases {
        async_fs_io::write_bytes(
            source.path().join(format!("cases/case-{index}.md")),
            (format!(
                "---\ntitle: Case {index}\nsummary: Independent source case \
                 {index}.\nis-part-of: []\n---\n\nAuthored prose {index}."
            ))
            .as_ref(),
        )
        .await?;
    }
    let config = source.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:collector <urn:c>;ga:target <urn:t>. <urn:c> a ga:CollectorUse;ga:collectorType ga:AuthoredUseCasesCollector;ga:source "cases". <urn:t> a ga:Target;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site";ga:scope <urn:s>;ga:profile <urn:f>. <urn:s> a ga:Scope. <urn:f> a ga:Profile."#).as_ref()).await?;
    let built =
        website::collect(source.path(), &config, "urn:p", "urn:t", 4).await?;
    let publisher = Publisher::new(built.dataset.clone())
        .with_edition(grapharch_core::pdf_name::Edition::Default);
    built.dataset.record_queries();
    let PublishOutcome::Published(site) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("website failed")
    };
    let work = built.dataset.recorded_work()?;
    for index in 0..cases {
        let html = tokio::fs::read_to_string(
            site.directory
                .join(format!("cases/case-{index}/index.html")),
        )
        .await?;
        assert!(html.contains(&format!("Authored prose {index}.")));
        assert!(html.contains("<object class=\"interactive-svg\""));
    }
    Ok((site.manifest.files.len(), work))
}

#[tokio::test]
async fn native_assets_have_a_separate_budget_from_authored_pages() -> Result<()>
{
    let (_, small) = rendered_cases(33).await?;
    let (files, large) = rendered_cases(132).await?;
    assert!(files > 256);
    // Indexing the references of every page must not join each graph with
    // every other: four times the pages would cost sixteen times as much.
    assert!(
        small > 0 && large <= small * 5,
        "{small} -> {large} solutions"
    );
    Ok(())
}
