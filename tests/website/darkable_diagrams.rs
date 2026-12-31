//! Material image fragments and `<object>` SVG diagrams: `#darkable` pairs a
//! diagram with its `_dark` sibling, `#only-light`/`#only-dark` select a
//! scheme, and stylesheet-free diagrams are inlined as accessible SVG.
use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::{dataset::Dataset, writer::GraphWriter},
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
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

/// A captioned figure has one picture. Its light and dark renditions stay in
/// it, however the page names them and lays the figure out, and print shows the
/// light one. What reads an image in the text reads it in a figure too.
#[tokio::test]
async fn a_captioned_figure_shows_its_image_in_every_form() -> Result<()> {
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:d:project> a ga:Project; ga:target <urn:d:site>, <urn:d:pdf> .
<urn:d:scope> a ga:Scope . <urn:d:profile> a ga:Profile .
<urn:d:authority> a <https://ekgf.org/ontology/artifact-governance#Authority> ; <http://www.w3.org/2000/01/rdf-schema#label> "Example authority"@en ; ga:slug "example" .
<urn:d:pdf> a ga:Target; ga:scope <urn:d:scope>; ga:profile <urn:d:profile>; ga:renderer ga:TypstRenderer; ga:documentType ga:SpecificationDocument; ga:slug "pdf"; ga:publisher <urn:d:authority>; ga:destination "pdf" .
<urn:d:site> a ga:Target; ga:scope <urn:d:scope>; ga:profile <urn:d:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" ."#).as_ref()).await?;
    async_fs_io::ensure_dir(source.path().join("out")).await?;
    for (name, label) in
        [("life", "LIGHT"), ("life_dark", "DARK"), ("single", "ONLY")]
    {
        async_fs_io::write_bytes(
            source.path().join(format!("out/{name}.svg")),
            (svg(label)).as_ref(),
        )
        .await?;
    }
    let both: &[&str] = &["dark", "light"];
    let bodies = [
        ("![Lifecycle](out/life.svg#darkable)", both),
        (
            "![Lifecycle](out/life.svg#darkable){ width=\"240\" }",
            both,
        ),
        (
            "![Lifecycle](out/life.svg#darkable){ width=240 }",
            both,
        ),
        (
            "![Lifecycle](out/life.svg#only-light)\n![Lifecycle in the \
             dark](out/life_dark.svg#only-dark)",
            both,
        ),
        (
            "![Lifecycle in the dark](out/life_dark.svg#only-dark) \
             ![Lifecycle](out/life.svg#only-light)",
            both,
        ),
        (
            "![Lifecycle](out/life.svg){.only-light}\n\n![Lifecycle in the \
             dark](out/life_dark.svg){ .only-dark }",
            both,
        ),
        ("![Single](out/single.svg){ align=left }", &[]),
        ("![Single](out/single.svg){ loading=lazy }", &[]),
        // Without a dark version, the one that there is stays.
        ("![Single](out/single.svg#darkable)", &[]),
    ];
    let layouts = [
        "<figure markdown>\n\nBODY\n\n<figcaption>CAPTION</figcaption>\n</\
         figure>",
        "<figure markdown>\nBODY\n<figcaption>CAPTION</figcaption>\n</figure>",
        "<figure markdown=\"span\">\n  BODY\n  \
         <figcaption>CAPTION</figcaption>\n</figure>",
        "<figure markdown=\"span\">\n    BODY\n    <figcaption \
         markdown=\"span\">CAPTION</figcaption>\n</figure>",
        "<figure markdown=\"block\">\n\n    BODY\n\n    <figcaption \
         markdown>\n    CAPTION\n    </figcaption>\n</figure>",
        "<figure markdown=\"1\">BODY<figcaption \
         markdown=\"1\">CAPTION</figcaption></figure>",
    ];
    let mut page = "---\ntitle: Diagrams\npermalink: /\n---\n# \
                    Diagrams\n\n![In the text](out/single.svg){ width=300 \
                    loading=lazy }\n"
        .to_owned();
    let mut expected = Vec::new(); // bounded: the bodies in each layout.
    for layout in layouts {
        for (body, schemes) in bodies {
            let caption = format!("Caption {}", expected.len());
            page.push_str(&format!(
                "\n{}\n",
                layout
                    .replace("BODY", body)
                    .replace("CAPTION", &format!("{caption} *of it*"))
            ));
            expected.push((caption, schemes));
        }
    }
    async_fs_io::write_bytes(source.path().join("index.md"), page.as_ref())
        .await?;
    let built = website::collect(
        source.path(),
        &definitions,
        "urn:d:project",
        "urn:d:site",
        2,
    )
    .await?;
    let (writer, worker) =
        GraphWriter::spawn(built.dataset.clone(), 4, 1024 * 1024)?;
    let revision = Assembler::new(built.dataset.clone())
        .assemble("urn:d:project")
        .await?;
    let pdf = TargetPlanner::new(built.dataset.clone(), revision)
        .resolve(
            "urn:d:project",
            &NamedNode::new("urn:d:pdf")?,
            &writer,
        )
        .await?;
    drop(writer);
    worker.await??;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(&archive).await?;
    let reported = |kind: &str| {
        graph.contains(&format!(
            "<https://ekgf.org/ontology/grapharch#{kind}>"
        ))
    };
    assert!(reported("ImageDarkVariantMissing"));
    assert!(reported("ImageAttributeIgnored"));
    assert!(!reported("ImageUnresolved") && !reported("CollectionFailed"));
    let publisher = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default);
    let PublishOutcome::Published(site) =
        publisher.render(&built.plan, output.path()).await?
    else {
        panic!("a website is required")
    };
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    let document = Html::parse_document(&html);
    let all = Selector::parse("figure.ga-figure").unwrap();
    let image = Selector::parse("[data-image-scheme]").unwrap();
    let picture = Selector::parse("img").unwrap();
    let caption = Selector::parse("figcaption").unwrap();
    let figures = document.select(&all).collect::<Vec<_>>();
    assert_eq!(figures.len(), expected.len(), "{html}");
    for (figure, (label, renditions)) in figures.iter().zip(&expected) {
        let mut schemes = figure
            .select(&image)
            .map(|image| image.value().attr("data-image-scheme").unwrap())
            .collect::<Vec<_>>();
        schemes.sort_unstable();
        assert_eq!(schemes, **renditions, "{}", figure.html());
        assert_eq!(
            figure.select(&picture).count(),
            renditions.len().max(1),
            "{}",
            figure.html()
        );
        assert_eq!(
            figure
                .select(&caption)
                .map(|caption| caption.text().collect::<String>())
                .map(|caption| caption.trim().to_owned())
                .collect::<Vec<_>>(),
            [format!("{label} of it")]
        );
    }
    assert_eq!(
        html.matches("--figure-width:240px").count(),
        2 * layouts.len()
    );
    assert!(html.contains("width:300px"), "{html}");
    // Nothing of what the page says about its images is text.
    let text = Selector::parse("figure, p").unwrap();
    for element in document.select(&text) {
        let text = element.text().collect::<String>();
        assert!(!text.contains(['{', '#', '!']), "{text}");
    }
    let PublishOutcome::Published(pdf) =
        publisher.render(&pdf, output.path()).await?
    else {
        panic!("a PDF is required")
    };
    let typst = tokio::fs::read_to_string(pdf.typst_source()).await?;
    assert_eq!(
        typst.matches("#figure(kind: image").count(),
        expected.len(),
        "{typst}"
    );
    assert_eq!(
        typst.matches("image(").count(),
        // One in each figure, and the one in the text.
        expected.len() + 1,
        "{typst}"
    );
    assert!(!typst.contains("in the dark"), "{typst}");
    // Each is a block of its own, not an icon in a line of text.
    assert!(!typst.contains("height: 1em"), "{typst}");
    if let Some(preview) = std::env::var_os("GRAPHARCH_DARK_FIGURES_PREVIEW") {
        let preview = std::path::Path::new(&preview);
        async_fs_io::copy(
            pdf.pdf().expect("published PDF edition"),
            preview.join("document.pdf"),
        )
        .await?;
        for file in &site.manifest.files {
            let to = preview.join("site").join(file);
            async_fs_io::ensure_dir(to.parent().expect("a file")).await?;
            async_fs_io::copy(site.directory.join(file), to).await?;
        }
    }
    Ok(())
}

/// A figure needs no caption. What is not one image or table is shown as the
/// page's ordinary content, with a warning at its line: it never costs a page.
#[tokio::test]
async fn a_figure_never_leaves_its_page_out() -> Result<()> {
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#> .
<urn:d:project> a ga:Project; ga:target <urn:d:site> .
<urn:d:scope> a ga:Scope . <urn:d:profile> a ga:Profile .
<urn:d:site> a ga:Target; ga:scope <urn:d:scope>; ga:profile <urn:d:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" ."#).as_ref()).await?;
    for name in ["life", "life_dark", "single"] {
        async_fs_io::write_bytes(
            source.path().join(format!("{name}.svg")),
            (svg(name)).as_ref(),
        )
        .await?;
    }
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        concat!(
            "---\ntitle: Diagrams\npermalink: /\n---\n# Diagrams\n\n",
            "<figure markdown=\"span\">\n",
            "  ![Lifecycle](life.svg#darkable)\n",
            "</figure>\n\n",
            "<figure class=\"wide\" markdown>\n",
            "![First](single.svg)\n",
            "![Second](life.svg)\n",
            "<figcaption>Two *images*</figcaption>\n",
            "</figure>\n\n",
            "After.\n"
        )
        .as_ref(),
    )
    .await?;
    let built = website::collect(
        source.path(),
        &definitions,
        "urn:d:project",
        "urn:d:site",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("documentation.nq");
    built.dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(&archive).await?;
    assert!(graph.contains("grapharch#FigureShownAsContent>"));
    assert!(
        graph.lines().any(|quad| {
            quad.contains("grapharch#sourceLine>") && quad.contains("\"11\"")
        }),
        "the warning names the line of the figure"
    );
    let PublishOutcome::Published(site) = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("a website is required")
    };
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    let document = Html::parse_document(&html);
    let count = |selector: &str| {
        document.select(&Selector::parse(selector).unwrap()).count()
    };
    assert_eq!(count("figure.ga-figure"), 1, "{html}");
    assert_eq!(count("figure.ga-figure img"), 2, "{html}");
    assert_eq!(count("figcaption"), 0, "{html}");
    assert_eq!(
        count("img[alt=First], img[alt=Second]"),
        2,
        "{html}"
    );
    assert!(html.contains("Two <em>images</em>"), "{html}");
    assert!(html.contains("After."), "{html}");
    Ok(())
}
