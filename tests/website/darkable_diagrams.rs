//! Material image fragments and `<object>` SVG diagrams: `#darkable` pairs a
//! diagram with its `_dark` sibling, `#only-light`/`#only-dark` select a
//! scheme, and stylesheet-free diagrams are inlined as accessible SVG.
use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    scraper::{Html, Selector},
};

fn svg(label: &str) -> String {
    format!(
        r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="300px" height="100px" style="width:300px" viewBox="0 0 300 100"><g id="ent0001"><a href="/topic/#overview"><rect width="300" height="100"/><text x="10" y="50">{label}</text></a></g></svg>"##
    )
}

#[tokio::test]
async fn darkable_diagrams_pair_with_dark_variants_and_inline_accessibly()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:d:project> a ga:Project; ga:target <urn:d:site> .
<urn:d:scope> a ga:Scope . <urn:d:profile> a ga:Profile .
<urn:d:site> a ga:Target; ga:scope <urn:d:scope>; ga:profile <urn:d:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" ."#).as_ref()).await?;
    async_fs_io::ensure_dir(source.path().join("out")).await?;
    for name in ["model", "life"] {
        async_fs_io::write_bytes(
            source.path().join(format!("out/{name}.svg")),
            (svg("LIGHT")).as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            source.path().join(format!("out/{name}_dark.svg")),
            (svg("DARK")).as_ref(),
        )
        .await?;
    }
    async_fs_io::write_bytes(
        source.path().join("out/single.svg"),
        (svg("ONLY")).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        concat!(
            "---\ntitle: Diagrams\npermalink: /\n---\n# Diagrams\n\n<figure \
             markdown>\n<object data=\"out/model.svg#darkable\" \
             type=\"image/svg+xml\" width=\"240\">The maturity \
             model</object>\n</figure>\n",
            "\n![Lifecycle](out/life.svg#darkable)\n",
            "\n![Only dark](out/single.svg#only-dark)\n\n![No \
             pair](out/single.svg#darkable)\n"
        )
        .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("topic.md"),
        ("---\ntitle: Topic\npermalink: /topic/\n---\n# Topic\n\n## \
          Overview\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("nested.md"),
        ("---\ntitle: Nested\npermalink: /concept/details/\n---\n# \
          Nested\n\n<figure markdown>\n<object \
          data=\"out/life.svg#darkable\" \
          type=\"image/svg+xml\">Lifecycle</object>\n</figure>\n")
            .as_ref(),
    )
    .await?;
    let collected = website::collect(
        source.path(),
        &definitions,
        "urn:d:project",
        "urn:d:site",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    collected.dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(&archive).await?;
    assert!(graph.contains(
        "<https://ekgf.org/ontology/grapharch#ImageDarkVariantMissing>"
    ));
    // The dark variants are ordinary collected references, not a separate
    // resolution path.
    assert!(graph.contains("\"out/model_dark.svg\""));
    assert!(graph.contains("\"out/life_dark.svg\""));
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&collected.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    let document = Html::parse_document(&html);
    let select = |selector: &str| {
        document
            .select(&Selector::parse(selector).unwrap())
            .collect::<Vec<_>>()
    };
    let frames = select(".inline-svg-frame");
    assert_eq!(frames.len(), 2, "{html}");
    assert_eq!(
        frames[0].value().attr("data-image-scheme"),
        Some("light")
    );
    assert_eq!(
        frames[1].value().attr("data-image-scheme"),
        Some("dark")
    );
    assert!(
        frames[0]
            .value()
            .attr("style")
            .unwrap()
            .contains("width:240px")
    );
    let inline = select(".inline-svg-frame > svg[role=img]");
    assert_eq!(inline.len(), 2);
    assert_eq!(
        inline[0].value().attr("aria-label"),
        Some("The maturity model")
    );
    let ids = select(".inline-svg-frame svg g[id]")
        .iter()
        .map(|g| g.value().attr("id").unwrap().to_owned())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        ids.len(),
        2,
        "IDs are namespaced per diagram: {ids:?}"
    );
    assert!(html.contains("DARK") && html.contains("LIGHT"));
    assert_eq!(
        select(".inline-svg-frame svg a[href='topic/#overview']").len(),
        2
    );
    let nested = tokio::fs::read_to_string(
        publication.directory.join("concept/details/index.html"),
    )
    .await?;
    let nested = Html::parse_document(&nested);
    let links = Selector::parse(
        ".inline-svg-frame svg a[href='../../topic/#overview']",
    )
    .unwrap();
    assert_eq!(nested.select(&links).count(), 2);
    let images = select("img.image-color-variant");
    let schemes = images
        .iter()
        .map(|img| img.value().attr("data-image-scheme"))
        .collect::<Vec<_>>();
    assert_eq!(
        schemes,
        [Some("light"), Some("dark"), Some("dark")],
        "{html}"
    );
    assert!(!html.contains("#darkable") && !html.contains("#only-dark"));
    assert!(html.contains("alt=\"No pair\""));
    // Only the page's own colour-scheme choice swaps variants: a theme
    // without dark mode never shows a dark diagram on a light page.
    let css =
        tokio::fs::read_to_string(publication.directory.join("style.css"))
            .await?;
    assert!(css.contains(
        "html[data-color-scheme=\"dark\"] [data-image-scheme=\"dark\"]"
    ));
    assert!(!css.contains(
        "html:not([data-color-scheme=\"light\"]) [data-image-scheme"
    ));
    Ok(())
}
