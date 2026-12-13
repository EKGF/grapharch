use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

const CONFIG: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Method"; ga:target <urn:target> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:profile> a ga:Profile; ga:theme ga:EkgfTheme; ga:layout "documentation"; ga:navigation <urn:tabs>, <urn:sidebar> .
<urn:tabs> a ga:Navigation; dct:title "Sections"; ga:navigationRegion "primary"; ga:navigationEntry <urn:start>, <urn:learn> .
<urn:start> a ga:NavigationEntry; ga:page <urn:home>; ga:order 1; dct:title "Introduction" .
<urn:learn> a ga:NavigationEntry; ga:page <urn:guide>; ga:order 2; dct:title "Learn" .
<urn:sidebar> a ga:Navigation; dct:title "Method guide"; ga:navigationRegion "sidebar"; ga:navigationEntry <urn:group>, <urn:guide-entry>, <urn:again>, <urn:external> .
<urn:group> a ga:NavigationEntry; dct:title "Concepts"; ga:order 1 .
<urn:guide-entry> a ga:NavigationEntry; ga:page <urn:guide>; ga:parentEntry <urn:group>; ga:order 1; dct:title "Use cases" .
<urn:again> a ga:NavigationEntry; ga:page <urn:guide>; ga:order 2; dct:title "Quick reference"; ga:headingAnchor "details" .
<urn:external> a ga:NavigationEntry; ga:url "https://example.org/"; ga:order 3; dct:title "Elsewhere" .
"#;

async fn render(
    config: &str,
) -> Result<(tempfile::TempDir, std::path::PathBuf)> {
    render_with_extra_pages(config, 0).await
}

async fn render_with_extra_pages(
    config: &str,
    extra_pages: usize,
) -> Result<(tempfile::TempDir, std::path::PathBuf)> {
    let source = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (config).as_ref()).await?;
    for (path, title, id, body) in [
        (
            "index.md",
            "Home",
            "urn:home",
            "# Home\n\nWelcome.",
        ),
        (
            "guide.md",
            "Guide",
            "urn:guide",
            "# Guide\n\n<!-- summary-start -->\n## \
             Details\n\nUseful<br/>details.\n<!-- summary-end -->",
        ),
    ] {
        async_fs_io::write_bytes(
            source.path().join(path),
            (format!(
                "---\ntitle: {title}\nnav_exclude: true\ngrapharch:\n  \
                 subject: {id}\n---\n{body}\n"
            ))
            .as_ref(),
        )
        .await?;
    }
    if config.contains("sectioned") {
        async_fs_io::write_bytes(
            source.path().join("advanced.md"),
            ("---\ntitle: Advanced\nparent: Guide\ngrapharch:\n  subject: \
              urn:advanced\n---\n# Advanced\n\nNested content.\n")
                .as_ref(),
        )
        .await?;
    }
    if extra_pages != 0 {
        async_fs_io::write_bytes(
            source.path().join("Cargo.toml"),
            b"[package]\nname = 'navigation-fixture'\nversion = '0.1.0'\n"
                .as_slice(),
        )
        .await?;
        tokio::fs::create_dir(source.path().join("src")).await?;
        let declarations: String = (0..extra_pages)
            .map(|i| format!("pub fn unlinked_{i:04}() {{}}\n"))
            .collect();
        async_fs_io::write_bytes(
            source.path().join("src/lib.rs"),
            declarations.as_bytes(),
        )
        .await?;
    }
    let built = website::collect(
        source.path(),
        &definitions,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let archive = out.path().join("graph.nq");
    built.dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let destination = if config == CONFIG {
        std::env::var_os("GRAPHARCH_NAV_REVIEW")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| out.path().to_owned())
    } else {
        out.path().to_owned()
    };
    let PublishOutcome::Published(result) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, &destination)
        .await?
    else {
        panic!("published")
    };
    Ok((out, result.directory))
}

#[tokio::test]
async fn independent_navigation_trees_survive_source_removal() -> Result<()> {
    let (_out, site) = render(CONFIG).await?;
    let html = tokio::fs::read_to_string(site.join("guide/index.html")).await?;
    let document = scraper::Html::parse_document(&html);
    let sidebar = document
        .select(&scraper::Selector::parse(".site-navigation").unwrap())
        .next()
        .unwrap();
    assert_eq!(
        sidebar.value().attr("data-project"),
        Some("urn:project")
    );
    assert_eq!(
        sidebar.value().attr("data-target"),
        Some("urn:target")
    );
    let links = |selector: &str| {
        document
            .select(&scraper::Selector::parse(selector).unwrap())
            .map(|e| {
                (
                    e.text().collect::<String>(),
                    e.value().attr("href").unwrap_or("").to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(links(".primary-navigation a"), vec![
        ("Introduction".into(), "../".into()),
        ("Learn".into(), "../guide/".into())
    ]);
    let sidebar = links(".site-navigation a");
    assert_eq!(sidebar, vec![
        ("Use cases".into(), "../guide/".into()),
        (
            "Quick reference".into(),
            "../guide/#details".into()
        ),
        ("Elsewhere".into(), "https://example.org/".into())
    ]);
    assert!(html.contains("data-layout=\"documentation\""));
    assert!(html.contains("Method guide"));
    assert!(!html.contains("brand-version"));
    assert!(site.join("provenance.html").exists());
    Ok(())
}

#[tokio::test]
async fn navigation_rejects_cycles_unselected_pages_and_bad_anchors()
-> Result<()> {
    for (replace, with, expected) in [
        (
            "dct:title \"Concepts\"; ga:order 1",
            "dct:title \"Concepts\"; ga:parentEntry <urn:guide-entry>; \
             ga:order 1",
            "cycle",
        ),
        (
            "ga:page <urn:guide>",
            "ga:page <urn:absent>",
            "not selected",
        ),
        (
            "ga:headingAnchor \"details\"",
            "ga:headingAnchor \"missing\"",
            "anchor",
        ),
    ] {
        let result = render(&CONFIG.replace(replace, with)).await;
        assert!(result.is_err(), "expected {expected}");
        assert!(format!("{:#}", result.err().unwrap()).contains(expected));
    }
    Ok(())
}

#[tokio::test]
async fn source_path_navigation_resolves_to_collected_page_identity()
-> Result<()> {
    let config = CONFIG
        .replace("ga:page <urn:home>", "ga:sourcePath \"index.md\"")
        .replace(
            "ga:page <urn:guide>",
            "ga:sourcePath \"guide.md\"",
        );
    let (_out, site) = render_with_extra_pages(&config, 1024).await?;
    let html = tokio::fs::read_to_string(site.join("guide/index.html")).await?;
    assert!(html.contains("href=\"../guide/#details\""));
    assert!(html.contains("Use cases"));
    Ok(())
}

#[tokio::test]
async fn sectioned_navigation_scopes_pages_after_source_removal() -> Result<()>
{
    let config = CONFIG
        .replace(
            "ga:layout \"documentation\"",
            "ga:layout \"sectioned\"",
        )
        .replace(
            "ga:navigation <urn:tabs>, <urn:sidebar>",
            "ga:navigation <urn:tabs>",
        );
    let (_out, site) = render(&config).await?;
    for (route, current, absent) in [
        ("index.html", "Introduction", "Quick reference"),
        ("guide/index.html", "Learn", "Elsewhere"),
        ("advanced/index.html", "Learn", "Elsewhere"),
    ] {
        let html = tokio::fs::read_to_string(site.join(route)).await?;
        let doc = scraper::Html::parse_document(&html);
        let active = doc
            .select(
                &scraper::Selector::parse(
                    ".primary-navigation .active-section",
                )
                .unwrap(),
            )
            .next()
            .unwrap();
        assert_eq!(active.text().collect::<String>(), current);
        if route == "advanced/index.html" {
            assert_eq!(
                active.value().attr("aria-current"),
                Some("location")
            );
        }

        assert!(!html.contains("class=\"brand-version\""));
        assert!(!html.contains(absent));
        assert_eq!(
            doc.select(&scraper::Selector::parse(".site-navigation").unwrap())
                .count(),
            usize::from(current == "Learn")
        );
        if current == "Learn" {
            assert!(html.contains("Advanced"));
            let sidebar = doc
                .select(
                    &scraper::Selector::parse(".sidebar-navigation").unwrap(),
                )
                .next()
                .unwrap();
            assert!(!sidebar.text().collect::<String>().contains("Guide"));
            let primary_home = doc
                .select(
                    &scraper::Selector::parse(
                        ".primary-navigation a.active-section",
                    )
                    .unwrap(),
                )
                .next()
                .unwrap();
            assert_eq!(
                primary_home.value().attr("href"),
                Some("../guide/")
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn sectioned_homepage_can_stand_outside_the_chapter_tabs() -> Result<()> {
    let config = CONFIG
        .replace(
            "ga:layout \"documentation\"",
            "ga:layout \"sectioned\"",
        )
        .replace(
            "ga:navigation <urn:tabs>, <urn:sidebar>",
            "ga:navigation <urn:tabs>",
        )
        .replace("<urn:start>, <urn:learn>", "<urn:learn>");
    let (_out, site) = render(&config).await?;
    let home = tokio::fs::read_to_string(site.join("index.html")).await?;
    let doc = scraper::Html::parse_document(&home);
    let tabs = scraper::Selector::parse(".primary-navigation a").unwrap();
    assert_eq!(
        doc.select(&tabs)
            .map(|link| link.text().collect::<String>())
            .collect::<Vec<_>>(),
        ["Learn"]
    );
    let absent = scraper::Selector::parse(
        ".primary-navigation [aria-current], .site-navigation, .breadcrumbs",
    )
    .unwrap();
    assert!(doc.select(&absent).next().is_none());
    Ok(())
}

#[tokio::test]
async fn section_with_multiple_sidebar_roots_preserves_its_groups() -> Result<()>
{
    let config = CONFIG
        .replace(
            "ga:layout \"documentation\"",
            "ga:layout \"sectioned\"",
        )
        .replace(
            "ga:navigation <urn:tabs>, <urn:sidebar>",
            "ga:navigation <urn:tabs>",
        ) +
        "\n<urn:start> ga:parentEntry <urn:learn> .";
    let (_out, site) = render(&config).await?;
    let html = tokio::fs::read_to_string(site.join("guide/index.html")).await?;
    let doc = scraper::Html::parse_document(&html);
    let sidebar = doc
        .select(&scraper::Selector::parse(".sidebar-navigation").unwrap())
        .next()
        .unwrap();
    let text = sidebar.text().collect::<String>();
    assert!(
        text.contains("Home") &&
            text.contains("Guide") &&
            text.contains("Advanced")
    );
    Ok(())
}

#[tokio::test]
async fn sectioned_navigation_retains_authored_labels_around_pages()
-> Result<()> {
    let config = CONFIG
        .replace(
            "ga:layout \"documentation\"",
            "ga:layout \"sectioned\"",
        )
        .replace(
            "ga:navigation <urn:tabs>, <urn:sidebar>",
            "ga:navigation <urn:tabs>",
        ) +
        "\n<urn:tabs> ga:navigationEntry <urn:grouped>, \
         <urn:advanced-entry> .\n
         <urn:grouped> a ga:NavigationEntry; ga:parentEntry <urn:learn>;
            dct:title \"Publishing\"; ga:order 10 .
         <urn:advanced-entry> a ga:NavigationEntry; ga:parentEntry \
         <urn:grouped>;
            ga:page <urn:advanced>; ga:order 1 .";
    let (_out, site) = render(&config).await?;
    let html =
        tokio::fs::read_to_string(site.join("advanced/index.html")).await?;
    let document = scraper::Html::parse_document(&html);
    for selector in [
        ".site-navigation details[data-id='urn:grouped'][open] > summary > \
         span",
        ".site-navigation details[data-id='urn:grouped'] \
         a[aria-current=page][href='../advanced/']",
        ".primary-navigation .active-section[aria-current=location]",
        ".breadcrumbs span",
    ] {
        assert!(
            document
                .select(&scraper::Selector::parse(selector).unwrap())
                .next()
                .is_some(),
            "missing {selector}"
        );
    }
    assert!(html.contains("Publishing"));
    Ok(())
}

#[tokio::test]
async fn sectioned_navigation_rejects_unassigned_and_duplicate_pages()
-> Result<()> {
    let config = CONFIG
        .replace(
            "ga:layout \"documentation\"",
            "ga:layout \"sectioned\"",
        )
        .replace(
            "ga:navigation <urn:tabs>, <urn:sidebar>",
            "ga:navigation <urn:tabs>",
        );
    let missing = config.replace(
        "<urn:learn> a ga:NavigationEntry; ga:page <urn:guide>",
        "<urn:learn> a ga:NavigationEntry; ga:url \"https://example.org/\"",
    );
    assert!(
        format!("{:#}", render(&missing).await.unwrap_err())
            .contains("no primary navigation section")
    );
    let duplicate = format!(
        "{config}\n<urn:tabs> ga:navigationEntry <urn:duplicate> \
         .\n<urn:duplicate> a ga:NavigationEntry; ga:page <urn:guide>; \
         ga:order 3 ."
    );
    assert!(
        format!("{:#}", render(&duplicate).await.unwrap_err())
            .contains("assigns a page more than once")
    );
    Ok(())
}

#[tokio::test]
async fn sectioned_navigation_explains_why_it_refuses_an_independent_sidebar()
-> Result<()> {
    let config = CONFIG.replace(
        "ga:layout \"documentation\"",
        "ga:layout \"sectioned\"",
    );
    let error = format!("{:#}", render(&config).await.unwrap_err());
    assert!(
        error.contains("derives its sidebar from page ownership") &&
            error.contains("cannot lead to another website") &&
            error.contains("ga:layout \"documentation\""),
        "the refusal names the alternative for sites linking siblings: {error}"
    );
    Ok(())
}

#[tokio::test]
async fn relative_navigation_urls_follow_the_website_root_from_every_page()
-> Result<()> {
    let config = CONFIG.replace(
        "<urn:external> a ga:NavigationEntry; ga:url \"https://example.org/\"",
        "<urn:external> a ga:NavigationEntry; ga:url \"spec/main/\"",
    ) + "\n<urn:sidebar> ga:navigationEntry <urn:pdf>, \
                      <urn:mail> .\n<urn:pdf> a ga:NavigationEntry; ga:url \
                      \"documents/main/document.pdf\"; ga:order 4; dct:title \
                      \"PDF\" .\n<urn:mail> a ga:NavigationEntry; ga:url \
                      \"mailto:team@example.org\"; ga:order 5; dct:title \
                      \"Mail\" .";
    let (_out, site) = render(&config).await?;
    for route in ["index.html", "guide/index.html"] {
        let html = tokio::fs::read_to_string(site.join(route)).await?;
        let document = scraper::Html::parse_document(&html);
        // The deployment mount is unknown to the definitions; any mount works.
        let page = url::Url::parse(&format!(
            "https://host.example/any/mount/{route}"
        ))?;
        let targets = document
            .select(&scraper::Selector::parse(".site-navigation a").unwrap())
            .map(|link| {
                let href = link.value().attr("href").unwrap();
                (
                    link.text().collect::<String>(),
                    page.join(href).map(String::from),
                    href.to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let target = |label: &str| {
            targets
                .iter()
                .find(|(text, _, _)| text == label)
                .unwrap_or_else(|| panic!("{label} missing on {route}"))
        };
        assert_eq!(
            target("Elsewhere").1.as_deref().unwrap(),
            "https://host.example/any/mount/spec/main/"
        );
        assert_eq!(
            target("PDF").1.as_deref().unwrap(),
            "https://host.example/any/mount/documents/main/document.pdf"
        );
        assert_eq!(target("Mail").2, "mailto:team@example.org");
        assert!(!target("Elsewhere").2.starts_with('/'));
    }
    Ok(())
}

#[tokio::test]
async fn navigation_rejects_host_relative_and_unsafe_urls() -> Result<()> {
    for url in [
        "/spec/main/",
        "//cdn.example.org/spec/",
        "../outside/",
        "spec/../../outside/",
        "%2e%2e/outside/",
        "spec\\\\main/",
        "javascript:alert(1)",
        "ftp://example.org/",
        "http://[::1/",
    ] {
        let config = CONFIG.replace(
            "ga:url \"https://example.org/\"",
            &format!("ga:url \"{url}\""),
        );
        let message = format!(
            "{:#}",
            render(&config)
                .await
                .err()
                .unwrap_or_else(|| panic!("navigation URL accepted: {url}"))
        );
        assert!(
            message.contains("navigation URL"),
            "{url}: {message}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn authored_sidebar_uses_the_same_item_and_disclosure_component()
-> Result<()> {
    let (_out, site) = render(CONFIG).await?;
    let html = tokio::fs::read_to_string(site.join("guide/index.html")).await?;
    let doc = scraper::Html::parse_document(&html);
    let sidebar = doc
        .select(&scraper::Selector::parse(".site-navigation").unwrap())
        .next()
        .unwrap();
    let roots = scraper::Selector::parse("nav > ul").unwrap();
    assert!(sidebar.select(&roots).all(|list| {
        list.value().classes().any(|class| class == "sidebar-tree")
    }));
    for row in sidebar.select(&scraper::Selector::parse("nav li").unwrap()) {
        assert!(
            row.value().classes().any(|class| class == "sidebar-item"),
            "{}",
            row.html()
        );
    }
    let branch = sidebar
        .select(&scraper::Selector::parse("details[data-id]").unwrap())
        .next()
        .unwrap();
    assert!(
        branch.value().attr("open").is_some(),
        "active ancestor stays expanded"
    );
    assert!(
        branch
            .select(
                &scraper::Selector::parse("summary > .sidebar-label").unwrap()
            )
            .next()
            .is_some(),
        "a non-link group label retains its disclosure role"
    );
    assert!(
        sidebar
            .select(
                &scraper::Selector::parse(
                    "a.sidebar-link[href='https://example.org/']"
                )
                .unwrap()
            )
            .next()
            .is_some(),
        "validated external destinations remain external"
    );
    Ok(())
}
