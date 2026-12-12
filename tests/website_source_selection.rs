use {anyhow::Result, grapharch::publication::app::website};

#[tokio::test]
async fn authored_exclusions_are_applied_before_source_budget() -> Result<()> {
    let root = tempfile::tempdir()?;
    async_fs_io::create_dir(root.path().join("generated")).await?;
    for index in 0..260 {
        async_fs_io::write_bytes(
            root.path().join(format!("generated/{index}.md")),
            ("# Generated\n").as_ref(),
        )
        .await?;
    }
    async_fs_io::write_bytes(
        root.path().join("index.md"),
        ("# Authoritative page\n").as_ref(),
    )
    .await?;
    let defs = root.path().join("project.ttl");
    let config = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:project> a ga:Project; ga:target <urn:target>; ga:excludeSourcePath "generated", "future-output" .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile .
"#;
    async_fs_io::write_bytes(&defs, (config).as_ref()).await?;
    let built =
        website::collect(root.path(), &defs, "urn:project", "urn:target", 2)
            .await?;
    let archive = root.path().join("output.nq");
    built.dataset.export(archive.clone()).await?;
    let retained = tokio::fs::read_to_string(archive).await?;
    assert!(!retained.contains("# Generated"));
    assert!(retained.contains("excludeSourcePath"));
    async_fs_io::write_bytes(
        &defs,
        (config.replace("\"generated\"", "\"../escape\"")).as_ref(),
    )
    .await?;
    let error =
        website::collect(root.path(), &defs, "urn:project", "urn:target", 2)
            .await
            .err()
            .expect("unsafe exclusion rejected");
    assert!(
        error.to_string().contains("relative"),
        "{error:#}"
    );
    Ok(())
}

#[tokio::test]
async fn content_root_is_independent_from_project_dependencies() -> Result<()> {
    let root = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(root.path().join("docs")).await?;
    async_fs_io::create_dir(root.path().join("metadata")).await?;
    async_fs_io::write_bytes(
        root.path().join("README.md"),
        ("# Repository administration\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("docs/index.md"),
        ("# Product guide\n\n--8<-- \"shared.md\"\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("metadata/model.ttl"),
        ("<urn:model> <urn:label> \"Model source\" .").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.path().join("shared.md"),
        ("Shared authored explanation.\n").as_ref(),
    )
    .await?;
    let definitions = root.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:project> a ga:Project; ga:contentSource "docs"; ga:includeRoot "."; ga:target <urn:target>; ga:collector <urn:nav>, <urn:rdf> .
<urn:nav> a ga:CollectorUse; ga:collectorType ga:DocumentationNavigationCollector; ga:source "docs"; ga:navigationProfile <urn:profile> .
<urn:rdf> a ga:CollectorUse; ga:collectorType ga:RdfFileCollector; ga:source "metadata/model.ttl" .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile .
"#).as_ref()).await?;
    let built = website::collect(
        root.path(),
        &definitions,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let archive = output.path().join("graph.nq");
    built.dataset.export(archive.clone()).await?;
    root.close()?;
    let dataset = grapharch::publication::core::dataset::Dataset::memory()?;
    dataset.import(archive).await?;
    let grapharch::publication::renderers::registry::PublishOutcome::Published(
        result,
    ) = grapharch::publication::renderers::registry::Publisher::new(dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("published")
    };
    let home =
        tokio::fs::read_to_string(result.directory.join("index.html")).await?;
    assert!(home.contains("Product guide"));
    assert!(home.contains("Shared authored explanation."));
    assert!(!home.contains("Repository administration"));
    assert!(
        !async_fs_io::try_exists(result.directory.join("docs/index.html"))
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn pattern_exclusions_match_names_and_directories_at_any_depth()
-> Result<()> {
    let root = tempfile::tempdir()?;
    for (path, text) in [
        ("index.md", "# Kept home\n"),
        ("AGENTS.md", "# Excluded agent notes root\n"),
        (
            "guide/AGENTS.md",
            "# Excluded agent notes nested\n",
        ),
        ("guide/tests/case.md", "# Excluded nested tests\n"),
        ("tests/case.md", "# Excluded root tests\n"),
        ("guide/tests.md", "# Kept tests page\n"),
        (
            "guide/tests-notes/note.md",
            "# Kept similar directory\n",
        ),
        ("guide/AGENTS.md.md", "# Kept similar name\n"),
    ] {
        let file = root.path().join(path);
        async_fs_io::ensure_dir(file.parent().unwrap()).await?;
        async_fs_io::write_bytes(file, (text).as_ref()).await?;
    }
    let defs = root.path().join("project.ttl");
    let config = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:project> a ga:Project; ga:target <urn:target>; ga:excludeSourcePattern "**/AGENTS.md", "**/tests/" .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile .
"#;
    async_fs_io::write_bytes(&defs, (config).as_ref()).await?;
    let built =
        website::collect(root.path(), &defs, "urn:project", "urn:target", 2)
            .await?;
    let archive = root.path().join("output.nq");
    built.dataset.export(archive.clone()).await?;
    let retained = tokio::fs::read_to_string(archive).await?;
    assert!(!retained.contains("# Excluded"), "{retained}");
    for kept in [
        "# Kept home",
        "# Kept tests page",
        "# Kept similar directory",
        "# Kept similar name",
    ] {
        assert!(retained.contains(kept), "{kept}");
    }
    assert!(retained.contains("excludeSourcePattern"));
    for unsafe_pattern in ["../**/x.md", "/abs/**", "a\\\\b"] {
        async_fs_io::write_bytes(
            &defs,
            (config.replace("\"**/tests/\"", &format!("\"{unsafe_pattern}\"")))
                .as_ref(),
        )
        .await?;
        let error = website::collect(
            root.path(),
            &defs,
            "urn:project",
            "urn:target",
            2,
        )
        .await
        .err()
        .expect("unsafe pattern rejected");
        assert!(
            error.to_string().contains("source exclusion pattern"),
            "{unsafe_pattern}: {error:#}"
        );
    }
    Ok(())
}
