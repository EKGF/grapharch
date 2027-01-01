use {
    crate::{definitions as definitions_fixture, page_parts, recorded_images},
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    std::path::Path,
};

#[tokio::test]
async fn grapharch_documents_itself_from_an_exported_kg_without_source_files()
-> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let sources = tempfile::tempdir()?;
    let docs = sources.path().join("docs");
    copy_documentation(&root.join("docs"), &docs)?;
    copy_documentation(
        &root.join("examples"),
        &sources.path().join("examples"),
    )?;
    // This acceptance verifies our own site and native vocabulary from a
    // restored KG. Live upstream terms and gallery cases have separate gates;
    // an unrelated upstream outage must not change this fixture's inputs.
    // The pages link to the showcases at the public address of the website.
    // They are left out here, so the project says that they are not built.
    let definitions = docs.join("grapharch.ttl");
    std::fs::write(
        &definitions,
        definitions_fixture::edit_definitions(
            &std::fs::read_to_string(&definitions)?,
            &["showcasesSource", "collector", "include"],
            None,
        ).await? + "\n<urn:grapharch:docs> <https://ekgf.org/ontology/grapharch#collector> <urn:grapharch:docs:homepage-flow>, <urn:grapharch:docs:homepage-flow-dark>, <urn:grapharch:docs:homepage-flow-vertical>, <urn:grapharch:docs:homepage-flow-vertical-dark> .\n<urn:grapharch:docs> <https://ekgf.org/ontology/grapharch#publishedSeparately> \"showcases/\" .\n",
    )?;
    let built = recorded_images::collect_site(
        &docs,
        &docs.join("grapharch.ttl"),
        "urn:grapharch:docs",
        "urn:grapharch:docs:website",
        4,
    )
    .await?;
    let mut diagrams = built
        .dataset
        .select(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT \
             DISTINCT ?source WHERE {
            GRAPH ?graph { ?diagram a ga:FletcherDiagram ; ga:sourcePath \
             ?source }
        }"
            .into(),
        )
        .await?;
    let mut diagram_sources = Vec::new();
    while let Some(diagram) = diagrams.next().await? {
        diagram_sources.push(diagram["source"].to_string());
    }
    diagram_sources.sort();
    assert_eq!(diagram_sources, [
        "\"assets/publication-flow-dark.typ\"",
        "\"assets/publication-flow-vertical-dark.typ\"",
        "\"assets/publication-flow-vertical.typ\"",
        "\"assets/publication-flow.typ\"",
    ],);
    std::fs::remove_dir_all(sources.path())?;
    let mut constructs = built.dataset.select("SELECT ?kind (COUNT(DISTINCT ?subject) AS ?count) WHERE { VALUES ?kind { <https://ekgf.org/ontology/grapharch#Topic> <https://ekgf.org/ontology/grapharch#Example> } GRAPH ?graph { ?subject a ?kind } } GROUP BY ?kind".into()).await?;
    let mut kinds = 0;
    while constructs.next().await?.is_some() {
        kinds += 1;
    }
    assert_eq!(
        kinds, 2,
        "topics and code examples must be queryable constructs"
    );
    let mut example_fragments = built
        .dataset
        .select(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT \
             ?example ?fragment WHERE { GRAPH ?graph { ?example a ga:Example \
             ; ga:fragment ?fragment . ?fragment a ga:Fragment ; ga:body \
             ?body ; ga:subject ?example } } LIMIT 1"
                .into(),
        )
        .await?;
    assert!(
        example_fragments.next().await?.is_some(),
        "code examples must be reusable documentation fragments"
    );
    let temp = tempfile::tempdir()?;
    let export = temp.path().join("documentation.nq");
    built.dataset.export(export.clone()).await?;
    let restored = Dataset::memory()?;
    restored.import(export).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, &temp.path().join("output"))
        .await?
    else {
        panic!("expected self-documentation publication")
    };
    let site = &publication.directory;
    ontology_modules_are_data(site).await?;
    let home = tokio::fs::read_to_string(site.join("index.html")).await?;
    assert!(
        home.contains("rel=\"canonical\" href=\"https://ekgf.org/grapharch/\"")
    );
    assert!(!home.contains("name=\"robots\""));
    let sitemap = tokio::fs::read_to_string(site.join("sitemap.xml")).await?;
    assert!(sitemap.contains("<loc>https://ekgf.org/grapharch/</loc>"));
    let credit_document = scraper::Html::parse_document(&home);
    let credit = credit_document
        .select(
            &scraper::Selector::parse(
                "footer a[href='https://ekgf.org/grapharch/']",
            )
            .unwrap(),
        )
        .find(|link| {
            link.text().collect::<String>() ==
                format!(
                    "GraphArch {}",
                    grapharch_render_engine::generator_build::BUILD_LABEL
                )
        })
        .expect("generator credit retains its exact project link");
    assert_eq!(
        credit.text().collect::<String>(),
        format!(
            "GraphArch {}",
            grapharch_render_engine::generator_build::BUILD_LABEL
        )
    );
    assert_eq!(
        credit.value().attr("title"),
        Some(grapharch_render_engine::generator_build::BUILD_DETAILS)
    );
    assert_eq!(
        credit_document
            .select(&scraper::Selector::parse(".site-navigation").unwrap())
            .count(),
        0,
        "The homepage is a standalone landing page"
    );
    assert!(home.contains("class=\"project-layout\""));
    let paragraphs =
        scraper::Selector::parse(".project-hero-landing p").unwrap();
    assert!(
        credit_document.select(&paragraphs).any(|paragraph| {
            paragraph.text().collect::<String>() ==
                "Generate a thorough documentation website and professional \
                 PDF for your git repo"
        })
    );
    for removed in [
        "GraphArch can support any number of collector and renderer types.",
        "Get started",
        "Explore the gallery",
        "Build your publication",
        "connect your sources.",
        "choose a format and layout.",
        "configure your publication in RDF.",
        "add a collector, renderer, or improvement.",
        "GraphArch is an open-source",
    ] {
        let article = credit_document
            .select(&scraper::Selector::parse("article").unwrap())
            .next()
            .unwrap();
        assert!(
            !article.text().collect::<String>().contains(removed),
            "removed homepage copy: {removed}"
        );
    }
    let mut variants = std::collections::BTreeSet::new();
    for (viewport, scheme) in [
        ("wide", "light"),
        ("wide", "dark"),
        ("narrow", "light"),
        ("narrow", "dark"),
    ] {
        let selector = scraper::Selector::parse(&format!(
            "img[alt*='PDFs, \
             datasets'][data-image-scheme='{scheme}'][data-image-viewport='\
             {viewport}']"
        ))
        .unwrap();
        let mut images = credit_document.select(&selector);
        let image = images.next().expect("render the homepage theme variant");
        assert!(images.next().is_none());
        let svg = tokio::fs::read_to_string(
            site.join(image.value().attr("src").unwrap()),
        )
        .await?;
        let illustration = roxmltree::Document::parse(&svg)?;
        assert!(
            illustration
                .descendants()
                .any(|node| node.has_tag_name("use"))
        );
        assert!(
            !illustration.root_element().children().any(|node| {
                node.has_tag_name("path") || node.has_tag_name("rect")
            }),
            "the diagram canvas must be transparent"
        );
        assert!(
            variants.insert(svg),
            "distinct diagram for {viewport} {scheme}"
        );
    }

    let primary: Vec<_> = credit_document
        .select(&scraper::Selector::parse(".primary-navigation a").unwrap())
        .map(|link| link.text().collect::<String>())
        .collect();
    assert_eq!(primary, [
        "Documentation",
        "Collectors",
        "Renderers",
        "Gallery",
        "Data",
        "Quality"
    ]);

    assert!(!home.contains("language-mermaid"));

    let navigation_page =
        tokio::fs::read_to_string(site.join("usage/index.html")).await?;
    // The menu of the documentation is large, so its pages share one file.
    let shared = "<script src=\"../grapharch-parts/";
    assert!(navigation_page.contains(shared));
    let navigation_page = page_parts::whole(&navigation_page, site);
    assert!(navigation_page.contains("features/targets/"));
    let document = scraper::Html::parse_document(&navigation_page);
    assert_eq!(
        document
            .select(
                &scraper::Selector::parse(
                    ".site-navigation a[href='../overview/']"
                )
                .unwrap()
            )
            .count(),
        1,
        "The source-to-publications guide remains in Documentation"
    );

    let usage_children = scraper::Selector::parse(
        ".site-navigation details[data-id='urn:grapharch:docs:topic:usage'] > \
         ul > li",
    )
    .unwrap();
    let usage_label =
        scraper::Selector::parse(":scope > a, :scope > details > summary")
            .unwrap();
    let labels: Vec<_> = document
        .select(&usage_children)
        .map(|item| {
            item.select(&usage_label)
                .next()
                .expect("Usage sidebar item needs a label")
                .text()
                .collect::<String>()
        })
        .collect();
    assert_eq!(labels, [
        "Getting Started",
        "Publishing and deployment",
        "Site layout and navigation",
        "Specifications and ontologies",
        "Sources and integrations",
    ]);

    let goals = scraper::Selector::parse(
        ".site-navigation nav \
         details[data-id='urn:grapharch:docs:topic:other'] \
         details[data-id='urn:grapharch:docs:topic:other:architecture'] \
         a[href='../design-goals/']",
    )
    .unwrap();
    assert_eq!(
        document.select(&goals).count(),
        1,
        "Design Goals belongs under Other / Architecture and retains its route"
    );
    let branches =
        scraper::Selector::parse(".site-navigation nav details").unwrap();
    let identities: std::collections::HashSet<_> = document
        .select(&branches)
        .map(|branch| {
            branch
                .value()
                .attr("data-id")
                .expect("navigation branches require graph identities")
        })
        .collect();
    assert!(identities.contains("urn:grapharch:docs:topic:usage"));
    assert!(!identities.contains("urn:grapharch:docs:renderers:readme"));
    assert!(!identities.contains("urn:grapharch:docs:collectors:readme"));
    let renderer_page =
        tokio::fs::read_to_string(site.join("renderers/index.html")).await?;
    let renderer_page = page_parts::whole(&renderer_page, site);
    for (section, child) in
        [("collectors", "rdf-files"), ("renderers", "website")]
    {
        for (route, prefix) in [
            (format!("{section}/index.html"), "../"),
            (format!("{section}/{child}/index.html"), "../../"),
        ] {
            let html = tokio::fs::read_to_string(site.join(&route)).await?;
            let page =
                scraper::Html::parse_document(&page_parts::whole(&html, site));
            let sidebar = page
                .select(
                    &scraper::Selector::parse(".sidebar-navigation").unwrap(),
                )
                .next()
                .unwrap();
            let root_label = if section == "collectors" {
                "Collectors"
            } else {
                "Renderers"
            };
            assert_eq!(
                sidebar
                    .select(&scraper::Selector::parse("a").unwrap())
                    .filter(|link| {
                        link.text().collect::<String>() == root_label
                    })
                    .count(),
                0
            );
            assert!(!sidebar.text().collect::<String>().contains(" Collector"));
            let home_link = page
                .select(
                    &scraper::Selector::parse(
                        ".primary-navigation a.active-section",
                    )
                    .unwrap(),
                )
                .next()
                .unwrap();
            assert_eq!(
                home_link.value().attr("href"),
                Some(format!("{prefix}{section}/").as_str())
            );
        }
    }
    for route in [
        "website",
        "specification",
        "specification-pages",
        "bookshelf",
        "pdf",
        "html",
    ] {
        assert!(renderer_page.contains(&format!("{route}/")));
        assert!(
            async_fs_io::try_exists(
                site.join(format!("renderers/{route}/index.html"))
            )
            .await?
        );
    }

    assert!(identities.contains("urn:grapharch:docs:topic:other"));
    assert_eq!(
        identities.len(),
        document.select(&branches).count()
    );
    let sidebar = document
        .select(&scraper::Selector::parse(".site-navigation").unwrap())
        .next()
        .unwrap();
    assert_eq!(
        sidebar.value().attr("data-project"),
        Some("urn:grapharch:docs")
    );
    assert_eq!(
        sidebar.value().attr("data-target"),
        Some("urn:grapharch:docs:website")
    );
    let scripts: Vec<_> = document
        .select(&scraper::Selector::parse("script").unwrap())
        .collect();
    // Verify the complete allowlist of renderer-owned scripts in execution
    // order.
    let script_signature: Vec<_> = scripts
        .iter()
        .map(|script| {
            let mut attributes: Vec<_> = script.value().attrs().collect();
            attributes.sort_unstable();
            (attributes, script.text().collect::<String>())
        })
        .collect();
    let actual: Vec<_> = script_signature
        .iter()
        .map(|(attributes, body)| (attributes.as_slice(), body.trim()))
        .collect();
    let part = navigation_page
        .split_once("<script src=\"")
        .and_then(|(_, rest)| rest.split_once("<script src=\""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(address, _)| address)
        .unwrap();
    assert_eq!(actual, [
        (
            &[
                ("data-color-scheme-controller", ""),
                ("data-sidebar-prepaint", ""),
                ("src", "../grapharch.js"),
            ][..],
            ""
        ),
        (&[("src", part)][..], ""),
        (&[("defer", ""), ("src", "../search.js")][..], ""),
        (&[][..], "graphArch.navigation()"),
        (
            &[("data-back-to-top", "")][..],
            "graphArch.backToTop()"
        ),
        (
            &[("defer", ""), ("src", "../sidebar-resize.js")][..],
            ""
        ),
    ],);
    let shared = tokio::fs::read_to_string(site.join("grapharch.js")).await?;
    for source in [
        include_str!(
            "../../crates/grapharch-renderers-website/src/grapharch.js"
        ),
        include_str!("../../crates/grapharch-renderers-website/src/nav.js"),
        include_str!(
            "../../crates/grapharch-renderers-website/src/back_to_top.js"
        ),
        include_str!(
            "../../crates/grapharch-renderers-website/src/page_rail.js"
        ),
        include_str!(
            "../../crates/grapharch-renderers-website/src/sidebar-prepaint.js"
        ),
        include_str!(
            "../../crates/grapharch-renderers-website/src/color_scheme.js"
        ),
    ] {
        assert!(shared.contains(source));
    }
    assert_eq!(
        tokio::fs::read_to_string(site.join("search.js")).await?,
        concat!(
            include_str!(
                "../../crates/grapharch-renderers-website/src/search_index.js"
            ),
            include_str!(
                "../../crates/grapharch-renderers-website/src/search.js"
            )
        )
    );
    assert_eq!(
        tokio::fs::read_to_string(site.join("sidebar-resize.js")).await?,
        include_str!(
            "../../crates/grapharch-renderers-website/src/sidebar-resize.js"
        )
    );

    let guide = tokio::fs::read_to_string(
        site.join("usage/publication-pipeline/index.html"),
    )
    .await?;
    assert!(guide.contains("grapharch-revision"));
    assert!(!guide.contains("href=\"../other/ontology/publication.ttl\""));
    // The ontology's source file is documented by its Data page.
    assert!(site.join("data/ontologies/ga/index.html").exists());
    assert!(site.join("data/ontologies/ga/publication.ttl").exists());
    assert!(site.join("spec/develop/index.html").exists());
    assert!(publication.manifest.files.len() > 50);
    assert!(
        publication.manifest.diagnostics.is_empty(),
        "{:?}",
        publication.manifest.diagnostics
    );
    if std::env::var_os("GRAPHARCH_SELFDOC_PREVIEW").is_some() {
        copy_documentation(site, &root.join("output/homepage-review/site"))?;
    }
    Ok(())
}

fn copy_documentation(source: &Path, destination: &Path) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(['.', '_']) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_documentation(&entry.path(), &destination.join(name))?;
        } else {
            std::fs::copy(entry.path(), destination.join(name))?;
        }
    }
    Ok(())
}

async fn setup(source: &Path, home: &str) -> Result<()> {
    std::fs::write(
        source.join("grapharch.ttl"),
        definitions_fixture::edit_definitions(
            include_str!("../../docs/grapharch.ttl"),
            &[
                "ontologySource",
                "showcasesSource",
                "collector",
                "include",
                "navigation",
                "layout",
            ],
            None,
        )
        .await?,
    )?;
    std::fs::write(
        source.join("index.md"),
        format!(
            "---\ntitle: Home\npermalink: /\ngrapharch:\n  subject: \
             urn:topic:home\n---\n\n# Home\n\n{home}\n"
        ),
    )?;
    Ok(())
}

async fn collect_case(source: &Path) -> Result<website::CollectedWebsite> {
    recorded_images::collect_site(
        source,
        &source.join("grapharch.ttl"),
        "urn:grapharch:docs",
        "urn:grapharch:docs:website",
        2,
    )
    .await
}

#[tokio::test]
async fn logical_topics_and_examples_survive_source_moves() -> Result<()> {
    let source = tempfile::tempdir()?;
    setup(
        source.path(),
        "Intro.\n\n## Build\n\n```sh\ncargo build\n```",
    )
    .await?;
    let first = collect_case(source.path()).await?;
    std::fs::create_dir(source.path().join("chapters"))?;
    std::fs::rename(
        source.path().join("index.md"),
        source.path().join("chapters/start.md"),
    )?;
    let second = collect_case(source.path()).await?;
    async fn identities(dataset: &Dataset) -> Result<Vec<String>> {
        let mut rows = dataset.select("SELECT DISTINCT ?subject WHERE { VALUES ?kind { <https://ekgf.org/ontology/grapharch#Topic> <https://ekgf.org/ontology/grapharch#Example> } GRAPH ?graph { ?subject a ?kind } } ORDER BY ?subject".into()).await?;
        let mut ids = Vec::new();
        while let Some(row) = rows.next().await? {
            ids.push(row["subject"].to_string());
        }
        Ok(ids)
    }
    assert_eq!(
        identities(&first.dataset).await?.len(),
        3,
        "whitespace before the first heading must not create an empty topic"
    );
    assert_eq!(
        identities(&first.dataset).await?,
        identities(&second.dataset).await?
    );
    Ok(())
}

#[tokio::test]
async fn invalid_site_generations_preserve_the_previous_complete_site()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    setup(source.path(), "Valid initial content.").await?;
    let first = collect_case(source.path()).await?;
    Publisher::new(first.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&first.plan, output.path())
        .await?;
    let original = std::fs::read(output.path().join("site/index.html"))?;
    for body in [
        "[Missing](missing.md)",
        "[Missing heading](#absent)",
        "<script>alert(1)</script>",
    ] {
        setup(source.path(), body).await?;
        let broken = collect_case(source.path()).await?;
        assert!(
            Publisher::new(broken.dataset)
                .with_edition(grapharch_core::pdf_name::Edition::Default)
                .with_policy(
                    grapharch_core::build_policy::BuildPolicy::FailFast
                )
                .render(&broken.plan, output.path())
                .await
                .is_err(),
            "a fail-fast build stops at {body}"
        );
        assert_eq!(
            std::fs::read(output.path().join("site/index.html"))?,
            original
        );
    }
    // A lenient build of the same errors publishes a complete generation
    // with the fallbacks applied and a quality report.
    setup(
        source.path(),
        "[Missing](missing.md)\n\n<script>alert(1)</script>",
    )
    .await?;
    let lenient = collect_case(source.path()).await?;
    Publisher::new(lenient.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&lenient.plan, output.path())
        .await?;
    let page = std::fs::read_to_string(output.path().join("site/index.html"))?;
    assert!(page.contains("Missing") && !page.contains("<script>alert"));
    assert!(output.path().join("site/quality-issues.html").is_file());
    let original = std::fs::read(output.path().join("site/index.html"))?;
    setup(source.path(), "Valid again.").await?;
    std::fs::write(
        source.path().join("other.md"),
        "---\ntitle: Other\npermalink: /\n---\nOther",
    )?;
    let duplicate = collect_case(source.path()).await?;
    Publisher::new(duplicate.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&duplicate.plan, output.path())
        .await?;
    // The page that states the address has it.
    assert_ne!(
        std::fs::read(output.path().join("site/index.html"))?,
        original
    );
    let issues = std::fs::read_to_string(
        output.path().join("site/quality-issues.html"),
    )?;
    assert!(
        issues.contains(
            "index.md is not published, because other.md has the same address"
        ),
        "{issues}"
    );
    Ok(())
}

#[tokio::test]
async fn website_ownership_rejects_unowned_nested_files() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    setup(source.path(), "Initial").await?;
    std::fs::write(
        source.path().join("child.md"),
        "---\ntitle: Child\n---\n# Child",
    )?;
    let built = collect_case(source.path()).await?;
    let publisher = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default);
    publisher.render(&built.plan, output.path()).await?;
    let foreign = output.path().join("site/child/foreign.txt");
    std::fs::write(&foreign, "owned by someone else")?;
    let error = publisher
        .render(&built.plan, output.path())
        .await
        .err()
        .unwrap();
    assert!(
        error.to_string().contains("unowned artifact"),
        "{error:#}"
    );
    assert_eq!(
        std::fs::read_to_string(foreign)?,
        "owned by someone else"
    );
    Ok(())
}

#[tokio::test]
async fn callouts_render_labels_without_leaking_markers_or_changing_regular_quotes()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let mut body = String::new();
    for kind in ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"] {
        body.push_str(&format!("> [!{kind}]\n> Keep **formatted text** and [links](https://example.org).\n>\n> A second paragraph.\n\n"));
    }
    body.push_str(
        "> Ordinary quotation.\n\nAn inline marker [!NOTE] stays \
         literal.\n\n```text\n> [!WARNING]\n```\n",
    );
    setup(source.path(), &body).await?;
    let built = collect_case(source.path()).await?;
    let PublishOutcome::Published(publication) = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("expected publication")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    let document = scraper::Html::parse_document(&html);
    for kind in ["note", "tip", "important", "warning", "caution"] {
        let selector = scraper::Selector::parse(&format!(
            "blockquote.markdown-alert-{kind}"
        ))
        .unwrap();
        let callout = document
            .select(&selector)
            .next()
            .unwrap_or_else(|| panic!("missing {kind} callout"));
        let text = callout.text().collect::<String>();
        assert!(!text.contains("[!"), "marker leaked: {text}");
        let label = scraper::Selector::parse(".callout-title").unwrap();
        assert_eq!(
            callout
                .select(&label)
                .next()
                .unwrap()
                .text()
                .collect::<String>()
                .to_lowercase(),
            kind
        );
        assert!(
            callout
                .inner_html()
                .contains("<strong>formatted text</strong>")
        );
        assert!(text.contains("A second paragraph."));
    }
    assert!(html.contains("<blockquote>\n<p>Ordinary quotation.</p>"));
    assert!(html.contains("An inline marker [!NOTE] stays literal."));
    assert!(html.contains("&gt; [!WARNING]"));
    Ok(())
}

#[tokio::test]
async fn gfm_task_lists_preserve_completion_states_and_mixed_nested_list_semantics()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    setup(
        source.path(),
        "- [ ] Pending **work**\n- [x] Completed work\n  - [ ] Nested task\n- \
         Ordinary bullet\n\n1. [x] Ordered task\n2. Ordinary numbered \
         item\n\n~~Removed text~~\n\n| Column | Value |\n| --- | --- |\n| One \
         | Two |",
    )
    .await?;
    let built = collect_case(source.path()).await?;
    let PublishOutcome::Published(publication) = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("expected publication")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    let document = scraper::Html::parse_document(&html);
    let tasks = scraper::Selector::parse("li.task-list-item").unwrap();
    assert_eq!(document.select(&tasks).count(), 4);
    let checked = scraper::Selector::parse(
        "li.task-list-item > input[type=checkbox][checked][disabled]",
    )
    .unwrap();
    assert_eq!(document.select(&checked).count(), 2);
    let unchecked = scraper::Selector::parse(
        "li.task-list-item > input[type=checkbox][disabled]:not([checked])",
    )
    .unwrap();
    assert_eq!(document.select(&unchecked).count(), 2);
    assert!(html.contains("<li>Ordinary bullet</li>"));
    assert!(html.contains("<li>Ordinary numbered item</li>"));
    assert!(html.contains("<del>Removed text</del>"));
    assert!(html.contains("<table>"));
    Ok(())
}

#[tokio::test]
async fn repository_link_and_icon_follow_pinned_project_metadata() -> Result<()>
{
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    setup(source.path(), "Repository metadata").await?;
    let definitions = definitions_fixture::edit_definitions(
        include_str!("../../docs/grapharch.ttl"),
        &[
            "ontologySource",
            "showcasesSource",
            "collector",
            "include",
            "navigation",
            "layout",
        ],
        Some((
            "urn:grapharch:docs",
            "https://github.com/example/another-project",
        )),
    )
    .await?;
    std::fs::write(source.path().join("grapharch.ttl"), &definitions)?;
    let built = collect_case(source.path()).await?;
    let PublishOutcome::Published(publication) = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("expected publication")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    let document = scraper::Html::parse_document(&html);
    let selector = scraper::Selector::parse("a.source-link").unwrap();
    let link = document.select(&selector).next().unwrap();
    assert_eq!(
        link.value().attr("href"),
        Some("https://github.com/example/another-project")
    );
    assert_eq!(
        link.value().attr("aria-label"),
        Some("View source on GitHub")
    );
    assert!(
        link.select(
            &scraper::Selector::parse("svg[data-icon=github]").unwrap()
        )
        .next()
        .is_some()
    );
    Ok(())
}

#[tokio::test]
async fn generation_credit_is_in_the_footer_not_the_navigation() -> Result<()> {
    let source = tempfile::tempdir()?;
    setup(source.path(), "Welcome to the documentation.").await?;
    let built = collect_case(source.path()).await?;
    let output = tempfile::tempdir()?;
    let PublishOutcome::Published(publication) = Publisher::new(built.dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("publication required")
    };
    let html =
        std::fs::read_to_string(publication.directory.join("index.html"))?;
    let document = scraper::Html::parse_document(&html);
    let navigation = document
        .select(&scraper::Selector::parse(".site-navigation").unwrap())
        .next()
        .unwrap();
    assert!(
        !navigation
            .text()
            .collect::<String>()
            .contains("Generated by GraphArch"),
        "navigation should contain navigation, not generation credit"
    );
    let footer = document
        .select(
            &scraper::Selector::parse(
                "footer .site-footer-notes p.site-footer-credit",
            )
            .unwrap(),
        )
        .next()
        .unwrap();
    assert_eq!(
        footer
            .text()
            .collect::<String>()
            .split('·')
            .next()
            .unwrap()
            .trim(),
        format!(
            "Generated by GraphArch {}",
            grapharch_render_engine::generator_build::BUILD_LABEL
        )
    );
    let footer_text = footer.text().collect::<String>();
    assert!(
        !footer_text.contains("from its documentation graph"),
        "the obsolete generation wording must not remain in the footer"
    );
    assert_eq!(
        footer_text.trim(),
        format!(
            "Generated by GraphArch {} · Provenance",
            grapharch_render_engine::generator_build::BUILD_LABEL
        )
    );
    // The EKGF theme's own footer note precedes the engine's credit line.
    let notes = document
        .select(
            &scraper::Selector::parse("footer .site-footer-notes p").unwrap(),
        )
        .map(|note| note.text().collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(
        notes[notes.len() - 2].trim(),
        "Documentation home · EKGF identity credits · GraphArch license"
    );
    assert_eq!(
        footer
            .select(
                &scraper::Selector::parse("a[href='provenance.html']").unwrap()
            )
            .count(),
        1,
        "the footer exposes the provenance report"
    );
    assert!(
        async_fs_io::metadata(publication.directory.join("provenance.html"))
            .await?
            .is_file()
    );
    let credit_selector =
        scraper::Selector::parse("a[href='https://ekgf.org/grapharch/']")
            .unwrap();
    assert_eq!(
        footer.select(&credit_selector).count(),
        1,
        "the footer must have exactly one versioned Grapharch link"
    );
    let credit = footer
        .select(&credit_selector)
        .next()
        .expect("versioned generator credit must link to Grapharch");
    let home = document
        .select(
            &scraper::Selector::parse("footer .site-footer-notes a").unwrap(),
        )
        .find(|link| link.text().collect::<String>() == "Documentation home")
        .expect("the documentation home link must remain in the footer");
    assert_eq!(
        url::Url::parse("https://example.org/docs/index.html")?
            .join(home.value().attr("href").unwrap())?
            .as_str(),
        "https://example.org/docs/"
    );
    assert_eq!(
        credit.text().collect::<String>(),
        format!(
            "GraphArch {}",
            grapharch_render_engine::generator_build::BUILD_LABEL
        )
    );
    assert_eq!(html.matches("Generated by ").count(), 1);
    Ok(())
}

/// The GraphArch docs have a page for each of their ontologies under Data →
/// Ontologies. The Data sidebar lists those without a specification; Specs
/// lists the others. The publication ontology's page links the one
/// specification the docs configure at `spec/develop/`, in its standalone
/// layout; the other ontologies' specifications are generated beneath their
/// pages.
async fn ontology_modules_are_data(site: &Path) -> Result<()> {
    let read = |route: &str| {
        let path = site.join(route).join("index.html");
        async move {
            let html =
                tokio::fs::read_to_string(&path).await.map_err(|error| {
                    anyhow::anyhow!("{}: {error}", path.display())
                })?;
            Ok::<_, anyhow::Error>(scraper::Html::parse_document(
                &page_parts::whole(&html, site),
            ))
        }
    };
    let selector = |text: &str| scraper::Selector::parse(text).unwrap();
    let publication = read("data/ontologies/ga").await?;
    let listed: Vec<String> = publication
        .select(&selector(
            ".site-navigation nav[aria-label=Ontologies] a",
        ))
        .map(|a| a.text().collect::<String>().trim().to_owned())
        .collect();
    // The publication ontology has a specification, which Specs lists; an
    // ontology without one is listed here.
    assert!(
        !listed.iter().any(|label| {
            label.contains("GraphArch documentation and publication ontology")
        }),
        "the publication ontology is listed in Specs alone: {listed:?}"
    );
    assert!(
        listed
            .iter()
            .any(|label| label.contains("GraphArch reasoning provenance")),
        "an ontology without a specification is listed: {listed:?}"
    );
    // A module whose terms the publication ontology defines is one of its
    // files: it has no sidebar entry of its own, and its page, beneath the
    // ontology's, names the ontology. The Overview counts its terms.
    assert!(
        !listed
            .iter()
            .any(|label| label.contains("website-presentation")),
        "{listed:?}"
    );
    let module =
        read("data/ontologies/ga/other/ontology/website-presentation.ttl")
            .await?;
    let part_of = module
        .select(&selector("main"))
        .map(|main| main.text().collect::<String>())
        .collect::<String>();
    assert!(
        part_of.contains(
            "Part of GraphArch documentation and publication ontology"
        ),
        "the module page names its ontology"
    );
    let href = publication
        .select(&selector("main a"))
        .find(|a| a.text().collect::<String>() == "Read the specification")
        .and_then(|a| a.value().attr("href"))
        .expect("the publication ontology links its specification")
        .to_owned();
    assert_eq!(href, "../../../spec/develop/index.html");
    assert!(
        !site.join("spec/ga").exists(),
        "the configured specification is not built twice"
    );
    let website_sitemap =
        tokio::fs::read_to_string(site.join("sitemap.xml")).await?;
    assert!(
        website_sitemap
            .contains("<loc>https://ekgf.org/grapharch/spec/develop/</loc>")
    );
    let specification = read("spec/develop").await?;
    for metadata in [
        "link[rel=canonical][href='https://ekgf.org/grapharch/spec/develop/']",
        "meta[name=description]",
        "meta[property='og:image']",
    ] {
        assert!(
            specification.select(&selector(metadata)).next().is_some(),
            "missing {metadata}"
        );
    }
    let sitemap =
        tokio::fs::read_to_string(site.join("spec/develop/sitemap.xml"))
            .await?;
    assert!(
        sitemap.contains("<loc>https://ekgf.org/grapharch/spec/develop/</loc>")
    );
    for chrome in [
        "body.specification .head h1",
        "nav#toc",
        "link[href='style.css']",
    ] {
        assert!(
            specification.select(&selector(chrome)).next().is_some(),
            "spec/develop/ lacks {chrome}"
        );
    }
    Ok(())
}
