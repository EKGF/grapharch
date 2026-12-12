use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

#[tokio::test]
async fn website_metadata_survives_kg_restore_and_indexes_visible_pages()
-> Result<()> {
    let input = tempfile::tempdir()?;
    let settings = input.path().join("project.ttl");
    async_fs_io::write_bytes(&settings, (r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Example project"; ga:excludeSourcePattern "excluded.md"; ga:scope <urn:scope>; ga:target <urn:target> .
<urn:scope> a ga:Scope .
<urn:profile> a ga:Profile; ga:theme ga:EkgfProjectTheme .
<urn:target> a ga:Target; dct:title "Project website"; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site"; ga:thisVersion <https://example.org/project/> .
"#).as_ref()).await?;
    async_fs_io::write_bytes(
        input.path().join("index.md"),
        ("---\ntitle: Home\ndescription: A project & its \
          purpose.\npermalink: /\nnav_exclude: true\ngrapharch:\n  subject: \
          urn:home\n---\n# Example project\n\nAn introduction.\n\n[Get \
          started](guide.md)\n\n## Benefits\n\n### First benefit\n\nA \
          source-owned explanation.\n\n### Second benefit\n\nAnother \
          explanation.\n\n## Next steps\n\n[Read the guide](guide.md)\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        input.path().join("guide.md"),
        ("---\ntitle: Guide & reference\ndescription: Practical \
          guidance.\npermalink: /guide/\ngrapharch:\n  subject: \
          urn:guide\n---\n[Home](index.md)\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        input.path().join("hidden.md"),
        ("---\ntitle: Hidden\npermalink: /hidden/\nnoindex: \
          true\ngrapharch:\n  subject: urn:hidden\n---\n# Hidden\n")
            .as_ref(),
    )
    .await?;
    for (name, contents) in [
        (".gitignore", "git-ignored.md\n"),
        (".grapharchignore", "grapharch-ignored.md\n"),
        ("git-ignored.md", "# Git ignored"),
        ("grapharch-ignored.md", "# GraphArch ignored"),
        ("excluded.md", "# Explicitly excluded"),
        (".env", "DEMO=test"),
    ] {
        async_fs_io::write_bytes(input.path().join(name), contents.as_bytes())
            .await?;
    }
    let collected = website::collect(
        input.path(),
        &settings,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let export = tempfile::tempdir()?;
    collected
        .dataset
        .export(export.path().join("kg.nq"))
        .await?;
    input.close()?;
    let restored = Dataset::memory()?;
    restored.import(export.path().join("kg.nq")).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&collected.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(html.contains(
        "name=\"description\" content=\"A project &amp; its purpose.\""
    ));
    assert!(
        html.contains(
            "rel=\"canonical\" href=\"https://example.org/project/\""
        )
    );
    assert!(
        html.contains("property=\"og:site_name\" content=\"Example project\"")
    );
    let guide = tokio::fs::read_to_string(
        publication.directory.join("guide/index.html"),
    )
    .await?;
    assert!(guide.contains(
        "property=\"og:url\" content=\"https://example.org/project/guide/\""
    ));
    assert!(guide.contains(
        "property=\"og:image:alt\" content=\"Guide &amp; reference\""
    ));
    let mut cards = Vec::new();
    for page in [&html, &guide] {
        let head = page.split_once("</head>").unwrap().0;
        let image = head
            .split_once(
                "property=\"og:image\" content=\"https://example.org/project/",
            )
            .expect("absolute social image in initial HTML")
            .1
            .split('"')
            .next()
            .unwrap();
        assert!(image.starts_with("social-cards/"));
        assert!(publication.manifest.files.iter().any(|file| file == image));
        assert!(head.contains("property=\"og:image:alt\""));
        let bytes = tokio::fs::read(publication.directory.join(image)).await?;
        let png = image::load_from_memory_with_format(
            &bytes,
            image::ImageFormat::Png,
        )?;
        assert_eq!((png.width(), png.height()), (1200, 630));
        cards.push(bytes);
    }
    assert_ne!(
        cards[0], cards[1],
        "page titles must change the image"
    );
    let sitemap =
        tokio::fs::read_to_string(publication.directory.join("sitemap.xml"))
            .await?;
    assert!(sitemap.contains("<loc>https://example.org/project/guide/</loc>"));
    assert!(sitemap.contains("<loc>https://example.org/project/</loc>"));
    assert!(!html.contains("noindex"));
    for excluded in ["git-ignored", "grapharch-ignored", "excluded", ".env"] {
        assert!(!sitemap.contains(excluded));
        assert!(
            !async_fs_io::try_exists(publication.directory.join(excluded))
                .await?
        );
    }
    assert!(!sitemap.contains("provenance"));
    assert!(!sitemap.contains("/hidden/"));
    let hidden = tokio::fs::read_to_string(
        publication.directory.join("hidden/index.html"),
    )
    .await?;
    assert!(hidden.contains("name=\"robots\" content=\"noindex,follow\""));
    let search_index = tokio::fs::read_to_string(
        publication.directory.join("search-index.json"),
    )
    .await?;
    assert!(!search_index.contains("hidden/"));
    let error_page =
        tokio::fs::read_to_string(publication.directory.join("404.html"))
            .await?;
    assert!(error_page.contains("name=\"robots\" content=\"noindex,follow\""));
    assert!(!sitemap.contains("lastmod"));
    let robots =
        tokio::fs::read_to_string(publication.directory.join("robots.txt"))
            .await?;
    assert!(
        robots.contains("Sitemap: https://example.org/project/sitemap.xml")
    );
    let report = tokio::fs::read_to_string(
        publication.directory.join("provenance.html"),
    )
    .await?;
    assert!(report.contains("name=\"robots\" content=\"noindex,follow\""));
    Ok(())
}

#[tokio::test]
async fn malformed_canonical_bases_fail_publication() -> Result<()> {
    for base in [
        "urn:website",
        "https://example.org/no-slash",
        "https://user@example.org/",
        "https://example.org/?query=yes",
    ] {
        let input = tempfile::tempdir()?;
        let settings = input.path().join("project.ttl");
        async_fs_io::write_bytes(&settings, (format!(r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Example"; ga:scope <urn:scope>; ga:target <urn:target> .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile .
<urn:target> a ga:Target; dct:title "Website"; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site"; ga:thisVersion <{base}> ."#)).as_ref()).await?;
        async_fs_io::write_bytes(
            input.path().join("index.md"),
            ("---\ntitle: Home\npermalink: /\ngrapharch:\n  subject: \
              urn:home\n---\n# Home\n")
                .as_ref(),
        )
        .await?;
        let collected = website::collect(
            input.path(),
            &settings,
            "urn:project",
            "urn:target",
            1,
        )
        .await?;
        let output = tempfile::tempdir()?;
        assert!(
            Publisher::new(collected.dataset)
                .with_edition(
                    grapharch::publication::core::pdf_name::Edition::Default
                )
                .with_edition(
                    grapharch::publication::core::pdf_name::Edition::Default
                )
                .render(&collected.plan, output.path())
                .await
                .is_err(),
            "invalid canonical base {base}"
        );
    }
    Ok(())
}
