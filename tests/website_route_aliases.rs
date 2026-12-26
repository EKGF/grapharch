use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
};
const CONFIG: &str = r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:target <urn:t>. <urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site". <urn:s> a ga:Scope. <urn:f> a ga:Profile. <urn:section> ga:routeAlias "old/section/"."#;
#[tokio::test]
async fn aliases_redirect_to_retained_page_sections_without_sources()
-> Result<()> {
    let input = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        input.path().join("index.md"),
        ("---\naliases:\n  - legacy/\ngrapharch:\n  fragments:\n    section: \
          urn:section\n---\n# Home\n\n## Section\n\nRetained explanation.\n")
            .as_ref(),
    )
    .await?;
    let config = input.path().join("project.ttl");
    async_fs_io::write_bytes(&config, (CONFIG).as_ref()).await?;
    let built =
        website::collect(input.path(), &config, "urn:p", "urn:t", 2).await?;
    let archive = out.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(input.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("site failed")
    };
    let page =
        tokio::fs::read_to_string(site.directory.join("legacy/index.html"))
            .await?;
    assert!(page.contains("href=\"../\""));
    let section = tokio::fs::read_to_string(
        site.directory.join("old/section/index.html"),
    )
    .await?;
    assert!(section.contains("href=\"../../#section\""));
    assert!(section.contains("location.hash"));
    assert!(section.contains("location.replace"));
    Ok(())
}

#[tokio::test]
async fn colliding_aliases_fail_before_publication() -> Result<()> {
    // The address of a page is reported: see `page_addresses.rs`.
    for (alias, expected) in [("style.css/nested/", "collides")] {
        let input = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        async_fs_io::write_bytes(
            input.path().join("index.md"),
            (format!("---\naliases: [\"{alias}\"]\n---\n# Home\n")).as_ref(),
        )
        .await?;
        let config = input.path().join("project.ttl");
        async_fs_io::write_bytes(&config, (CONFIG).as_ref()).await?;
        let error =
            match website::collect(input.path(), &config, "urn:p", "urn:t", 2)
                .await
            {
                Err(error) => error,
                Ok(built) => {
                    Publisher::new(built.dataset)
                        .with_edition(
                            grapharch_core::pdf_name::Edition::Default,
                        )
                        .with_edition(
                            grapharch_core::pdf_name::Edition::Default,
                        )
                        .render(&built.plan, output.path())
                        .await
                        .err()
                        .expect("colliding alias must fail")
                },
            };
        assert!(
            format!("{error:#}").contains(expected),
            "{error:#}"
        );
        assert!(
            !output.path().join("site").exists(),
            "failed alias must not publish a partial site"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_unsafe_alias_is_reported_and_its_page_is_published() -> Result<()> {
    for alias in ["../escape/", "https://example.org/"] {
        let input = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        async_fs_io::write_bytes(
            input.path().join("index.md"),
            format!("---\naliases: [\"{alias}\", \"legacy/\"]\n---\n# Home\n")
                .as_ref(),
        )
        .await?;
        let config = input.path().join("project.ttl");
        async_fs_io::write_bytes(&config, (CONFIG).as_ref()).await?;
        let built =
            website::collect(input.path(), &config, "urn:p", "urn:t", 2)
                .await?;
        let archive = input.path().join("graph.nq");
        built.dataset.export(archive.clone()).await?;
        let graph = tokio::fs::read_to_string(archive).await?;
        assert!(
            graph.contains("does not redirect to it"),
            "{graph}"
        );
        Publisher::new(built.dataset)
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .render(&built.plan, output.path())
            .await?;
        let site = output.path().join("site");
        assert!(site.join("index.html").is_file());
        assert!(site.join("legacy/index.html").is_file());
        assert!(!output.path().join("escape").exists());
    }
    Ok(())
}
