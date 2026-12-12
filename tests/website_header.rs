use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

const SPECIFICATION: &str = "spec/harbour/index.html";

/// An ontology with an HTTP(S) IRI, a date and defined terms, so its
/// specification is generated without Git.
const HARBOUR: &str = r#"@prefix hb: <https://example.test/harbour/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct: <http://purl.org/dc/terms/> .
hb: a owl:Ontology ; rdfs:label "Harbour ontology"@en ;
  dct:description "Berths, vessels and their moorings."@en ;
  dct:modified "2026-05-04" .
hb:Berth a owl:Class ; rdfs:label "berth"@en ;
  rdfs:comment "A place where a vessel moors."@en ; rdfs:isDefinedBy hb: .
hb:atBerth a owl:ObjectProperty ; rdfs:label "at berth"@en ;
  rdfs:comment "Where a vessel is moored."@en ;
  rdfs:range hb:Berth ; rdfs:isDefinedBy hb: .
"#;

/// The Data entry and Spec tab link to the same standalone document.
async fn configured_data_chapter(site: &std::path::Path) -> Result<()> {
    let read = |route: &str| {
        let path = site.join(route);
        async move {
            Ok::<_, anyhow::Error>(scraper::Html::parse_document(
                &tokio::fs::read_to_string(path).await?,
            ))
        }
    };
    let home = read("index.html").await?;
    assert!(
        texts(&home, "header a").iter().any(|tab| tab == "Data"),
        "a Data tab: {:?}",
        texts(&home, "header a")
    );
    let ontology = read("data/ontologies/harbour/index.html").await?;
    assert!(
        texts(&ontology, ".site-navigation a")
            .iter()
            .any(|label| label == "Harbour ontology"),
        "{:?}",
        texts(&ontology, ".site-navigation a")
    );
    let link = ontology
        .select(&selector("main a"))
        .find(|a| a.text().collect::<String>() == "Read the specification")
        .and_then(|a| a.value().attr("href"))
        .expect("the ontology page links its specification")
        .to_owned();
    assert_eq!(
        url::Url::parse("https://example.org/data/ontologies/harbour/")?
            .join(&link)?
            .as_str(),
        format!("https://example.org/{SPECIFICATION}")
    );
    let tabs = texts(&home, "header .primary-navigation a");
    let data = tabs.iter().position(|tab| tab == "Data").expect("Data tab");
    assert_eq!(
        tabs.get(data + 1).map(String::as_str),
        Some("Spec")
    );
    let spec_tab = home
        .select(&selector("header .primary-navigation a"))
        .find(|a| a.text().collect::<String>() == "Spec")
        .and_then(|a| a.value().attr("href"))
        .expect("the Spec tab links directly to the only specification");
    assert_eq!(spec_tab.trim_end_matches('/'), "spec/harbour");
    let specification = read(SPECIFICATION).await?;
    for own in [
        ".head h1",
        "nav#toc",
        "dialog#spec-search",
        "link[href='style.css']",
    ] {
        assert!(
            specification.select(&selector(own)).next().is_some(),
            "the specification lacks {own}"
        );
    }
    assert!(
        specification
            .select(&selector(".site-navigation"))
            .next()
            .is_none(),
        "the specification carries the Data sidebar"
    );
    Ok(())
}

#[tokio::test]
async fn ekgf_header_uses_umbrella_strip_and_source_owned_project_links()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "GraphArch"; ga:scope <urn:scope>; ga:target <urn:target>; ga:repository <https://github.com/EKGF/grapharch> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:profile> a ga:Profile; ga:theme ga:EkgfTheme; ga:headerLink <urn:spec>, <urn:guide> .
<urn:spec> dct:title "Specification"; ga:url "spec/develop/"; ga:order 2 .
<urn:guide> dct:title "Get started"; ga:url "https://example.org/guide/"; ga:order 1 .
"#).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Home\npermalink: /\n---\n# GraphArch\n\nHome.\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("nested.md"),
        ("---\ntitle: Nested\npermalink: /guide/nested/\n---\n# \
          Nested\n\nGuide.\n")
            .as_ref(),
    )
    .await?;
    // A configured website has the Data chapter too: the ontology module
    // is a page under Data → Ontologies with its specification beneath it.
    async_fs_io::ensure_dir(source.path().join("ontology")).await?;
    async_fs_io::write_bytes(
        source.path().join("ontology/harbour.ttl"),
        (HARBOUR).as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("Cargo.toml"),
        b"[package]\nname = \"grapharch\"\nversion = \"1.0.0\"\nrepository = \"https://github.com/EKGF/grapharch\"\n".as_slice(),
    ).await?;
    let collected = website::collect(
        source.path(),
        &definitions,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let archive = output.path().join("kg.nq");
    collected.dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let directory = std::env::var_os("GRAPHARCH_HEADER_REVIEW")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| output.path().join("output"));
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&collected.plan, &directory)
        .await?
    else {
        panic!("publication expected")
    };
    for route in ["index.html", "guide/nested/index.html", "provenance.html"] {
        let html = tokio::fs::read_to_string(publication.directory.join(route))
            .await?;
        let document = scraper::Html::parse_document(&html);
        // The umbrella strip carries the parent's links, the site bar the
        // profile's own project links after its sections.
        assert_eq!(
            texts(
                &document,
                "header .umbrella-bar .umbrella-links a"
            ),
            ["About", "Quadrants", "Resources", "Membership", "Contact"]
        );
        assert_eq!(
            texts(&document, "header .site-bar .project-links a"),
            ["Get started", "Specification"]
        );
        let links = document
            .select(&selector("header .project-links a"))
            .collect::<Vec<_>>();
        let base =
            url::Url::parse(&format!("https://example.org/docs/{route}"))?;
        assert_eq!(
            base.join(links.last().unwrap().value().attr("href").unwrap())?
                .as_str(),
            "https://example.org/docs/spec/develop/"
        );
        // The site title is the project's dct:title, apart from the tabs.
        assert_eq!(
            texts(&document, "header .site-bar .site-title"),
            ["GraphArch"]
        );
        assert!(
            document
                .select(&selector(
                    "header :is(.primary-navigation, .project-links,                      .umbrella-bar) .site-title"
                ))
                .next()
                .is_none(),
            "site title rendered as a tab in {route}"
        );
        // The project switcher lists the EKGF members; only this one is
        // current.
        let home = document
            .select(&selector("header .site-bar a.site-title"))
            .next()
            .expect("site title links directly to the project home");
        assert_eq!(
            base.join(home.value().attr("href").expect("home href"))?
                .as_str(),
            "https://example.org/docs/"
        );
        assert!(
            document
                .select(&selector(
                    "header .umbrella-projects summary[aria-label='Switch \
                     project']"
                ))
                .next()
                .is_some()
        );
        assert_eq!(
            texts(
                &document,
                "header .umbrella-projects li .umbrella-project-title"
            ),
            [
                "GraphArch",
                "DPROD",
                "Triplify",
                "EKG Ontologies",
                "Method",
                "Catalog",
                "Maturity Model",
                "Principles"
            ]
        );
        assert_eq!(
            texts(
                &document,
                "header .umbrella-projects a[aria-current=true]                  .umbrella-project-title"
            ),
            ["GraphArch"]
        );
        assert!(
            document
                .select(&selector(
                    "header .umbrella-bar .umbrella-projects"
                ))
                .next()
                .is_none(),
            "project switcher must be in the site bar"
        );
        for selector_text in [
            "header.umbrella-header .umbrella-bar .brand-identity",
            "header .umbrella-bar .umbrella-marks .identity-mark",
            "header .site-bar .source-link",
            "header .site-bar .color-scheme-toggle",
            "header .site-bar .header-drawer-toggle[aria-expanded=false]",
        ] {
            assert!(
                document.select(&selector(selector_text)).next().is_some(),
                "missing {selector_text} in {route}"
            );
        }
        for absent in [".community-header-row", ".project-identity-row"] {
            assert!(
                document.select(&selector(absent)).next().is_none(),
                "single-bar row {absent} remains in {route}"
            );
        }
    }
    for (route, href) in [
        ("index.html", "repository/"),
        ("repository/index.html", "../repository/"),
        (
            "repository/releases/index.html",
            "../../repository/",
        ),
    ] {
        let page = scraper::Html::parse_document(
            &tokio::fs::read_to_string(publication.directory.join(route))
                .await?,
        );
        let repository = page
            .select(&selector("header .primary-navigation a"))
            .find(|link| link.text().collect::<String>() == "Repository")
            .expect("Repository belongs in primary navigation");
        assert_eq!(repository.value().attr("href"), Some(href));
        if route.starts_with("repository/") {
            assert_eq!(
                texts(
                    &page,
                    ".site-navigation nav[aria-label='Repository'] a"
                ),
                [
                    "Releases",
                    "Packages & downloads",
                    "Licensing & copyright",
                    "Contributing"
                ]
            );
        }

        assert_eq!(
            repository.value().attr("aria-current"),
            route.starts_with("repository/").then_some("page")
        );
        assert!(
            page.select(&selector(".repository-topic-links"))
                .next()
                .is_none()
        );
    }
    configured_data_chapter(&publication.directory).await?;
    // The breadcrumb icon links to the website home from a nested page.
    let nested = scraper::Html::parse_document(
        &tokio::fs::read_to_string(
            publication.directory.join("guide/nested/index.html"),
        )
        .await?,
    );
    let home = nested
        .select(&selector(".breadcrumbs a"))
        .next()
        .expect("first breadcrumb");
    assert_eq!(home.value().attr("href"), Some("../../"));
    assert_eq!(home.value().attr("aria-label"), Some("Home"));
    let icon = home
        .select(&selector("svg[aria-hidden=true]"))
        .next()
        .expect("decorative home icon");
    assert_eq!(icon.value().attr("viewBox"), Some("0 2 24 20"));
    // The EKGF brand opts into hanging its symbol left of the rail's text
    // line through ga:edgeAnchor; the rail is resizable before first paint.
    assert!(
        nested
            .select(&selector(
                ".umbrella-bar .brand-identity[data-edge-anchored]"
            ))
            .next()
            .is_some()
    );
    assert!(
        nested
            .select(&selector(
                "html[data-sidebar-width-property='--sidebar-width-preference'\
                 ] head script[data-sidebar-prepaint]"
            ))
            .next()
            .is_some(),
        "the saved rail width applies before first paint"
    );
    assert!(
        nested
            .select(&selector(
                ".site-navigation > #sidebar-resize[role=separator]"
            ))
            .next()
            .is_some(),
        "the sidebar offers its resizer"
    );
    assert!(
        async_fs_io::try_exists(
            publication.directory.join("sidebar-resize.js")
        )
        .await?
    );
    Ok(())
}

#[tokio::test]
async fn project_header_rejects_missing_titles_and_unsafe_urls() -> Result<()> {
    for entry in [
        "ga:url \"https://example.org/\"; ga:order 1",
        "dct:title \"Unsafe\"; ga:url \"javascript:alert(1)\"; ga:order 1",
        "dct:title \"Traversal\"; ga:url \"../elsewhere/\"; ga:order 1",
        "dct:title \"Host\"; ga:url \"/elsewhere/\"; ga:order 1",
        "dct:title \"Network\"; ga:url \"//cdn.example.org/\"; ga:order 1",
        "dct:title \"Encoded\"; ga:url \"%2e%2e/elsewhere/\"; ga:order 1",
    ] {
        let source = tempfile::tempdir()?;
        let definitions = source.path().join("project.ttl");
        async_fs_io::write_bytes(&definitions, (format!(r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> . @prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Header"; ga:scope <urn:scope>; ga:target <urn:target> .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile; ga:theme ga:EkgfTheme; ga:headerLink <urn:link> .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:link> {entry} .
"#)).as_ref()).await?;
        async_fs_io::write_bytes(
            source.path().join("index.md"),
            ("---\ntitle: Home\npermalink: /\n---\n# Home\n").as_ref(),
        )
        .await?;
        let collected = website::collect(
            source.path(),
            &definitions,
            "urn:project",
            "urn:target",
            2,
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
            "invalid header entry accepted: {entry}"
        );
    }
    Ok(())
}

fn selector(text: &str) -> scraper::Selector {
    scraper::Selector::parse(text).unwrap()
}

fn texts(document: &scraper::Html, text: &str) -> Vec<String> {
    document
        .select(&selector(text))
        .map(|element| element.text().collect::<String>().trim().to_owned())
        .collect()
}

/// Publish a one-page site from `definitions`, after a KG round trip.
async fn publish(definitions: &str) -> Result<Result<scraper::Html>> {
    let source = tempfile::tempdir()?;
    let path = source.path().join("project.ttl");
    async_fs_io::write_bytes(&path, (definitions).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ntitle: Home\npermalink: /\n---\n# Home\n\nHome.\n").as_ref(),
    )
    .await?;
    let collected = website::collect(
        source.path(),
        &path,
        "urn:project",
        "urn:target",
        2,
    )
    .await?;
    let output = tempfile::tempdir()?;
    let rendered = Publisher::new(collected.dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&collected.plan, output.path())
        .await;
    Ok(match rendered {
        Ok(PublishOutcome::Published(publication)) => {
            Ok(scraper::Html::parse_document(
                &tokio::fs::read_to_string(
                    publication.directory.join("index.html"),
                )
                .await?,
            ))
        },
        Ok(_) => panic!("publication expected"),
        Err(error) => Err(error),
    })
}

const PREFIXES: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> . \
                        @prefix dct: <http://purl.org/dc/terms/> .\n";

fn project(profile: &str, extra: &str) -> String {
    format!(
        "{PREFIXES}<urn:project> a ga:Project; dct:title \"Tool\"; ga:scope \
         <urn:scope>; ga:target <urn:target>; ga:repository \
         <https://github.com/example/tool> .\n<urn:scope> a ga:Scope .\n\
         <urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile \
         <urn:profile>; ga:renderer \
         <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; \
         ga:destination \"site\" .\n<urn:profile> a ga:Profile; \
         {profile} .\n{extra}"
    )
}

const FAMILY: &str = r#"
<urn:family> a ga:Umbrella; dct:title "Example"; ga:brandLogo <urn:brand>;
    ga:umbrellaMember <urn:guide>, <urn:tool> .
<urn:brand> a ga:BrandMark; dct:title "Example"; ga:wordmark "Example"; ga:url "https://example.org/";
    ga:image "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=" .
<urn:tool> a ga:UmbrellaMember; dct:title "Tool"; dct:description "The tool"; ga:url "https://example.org/tool/"; ga:order 1;
    ga:repository <https://github.com/example/tool.git> .
<urn:guide> a ga:UmbrellaMember; dct:title "Guide"; dct:description "The guide"; ga:url "https://example.org/guide/"; ga:order 2 .
"#;

#[tokio::test]
async fn profile_umbrella_replaces_the_theme_family_and_marks_the_current_member()
-> Result<()> {
    let document = publish(&project(
        "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
        FAMILY,
    ))
    .await??;
    assert_eq!(
        texts(
            &document,
            "header .site-bar .umbrella-site-brand > a.site-title"
        ),
        ["Tool"]
    );
    assert_eq!(
        texts(
            &document,
            "header .umbrella-projects .umbrella-project-title"
        ),
        ["Tool", "Guide"]
    );
    assert_eq!(
        texts(
            &document,
            "header .umbrella-projects [aria-current] .umbrella-project-title"
        ),
        ["Tool"]
    );
    assert!(
        document
            .select(&selector("header .umbrella-links"))
            .next()
            .is_none(),
        "an umbrella without header links renders an empty link list"
    );
    assert_eq!(texts(&document, "header .site-title"), ["Tool"]);
    assert!(
        document
            .select(&selector(
                ".umbrella-bar .brand-identity:not([data-edge-anchored])"
            ))
            .next()
            .is_some(),
        "a brand without ga:edgeAnchor keeps its outer box on the rail's text \
         line"
    );
    Ok(())
}

#[tokio::test]
async fn website_without_umbrella_keeps_the_single_bar_header() -> Result<()> {
    let document =
        publish(&project("ga:theme ga:RepositoryTheme", "")).await??;
    for absent in [
        ".umbrella-header",
        ".umbrella-bar",
        ".site-bar",
        ".umbrella-projects",
        ".header-drawer-toggle",
    ] {
        assert!(
            document.select(&selector(absent)).next().is_none(),
            "standalone header renders {absent}"
        );
    }
    assert!(
        document
            .select(&selector("header.repository-header"))
            .next()
            .is_some()
    );
    Ok(())
}

#[tokio::test]
async fn invalid_umbrella_is_a_diagnostic_error() -> Result<()> {
    for (case, profile, extra, expected) in [
        (
            "untyped",
            "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
            "<urn:family> dct:title \"Example\" .".to_owned(),
            "is not a declared ga:Umbrella",
        ),
        (
            "no members",
            "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
            FAMILY.replace(
                "ga:umbrellaMember <urn:guide>, <urn:tool>",
                "ga:url \"https://example.org/\"",
            ),
            "declares no ga:umbrellaMember",
        ),
        (
            "member without description",
            "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
            FAMILY.replace("dct:description \"The guide\"; ", ""),
            "requires dct:description",
        ),
        (
            "duplicate order",
            "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
            FAMILY.replace("ga:order 2", "ga:order 1"),
            "distinct ga:order",
        ),
        (
            "no brand",
            "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
            FAMILY.replace("ga:brandLogo <urn:brand>;", ""),
            "requires ga:brandLogo",
        ),
        (
            "ambiguous current",
            "ga:theme ga:EkgfTheme; ga:umbrella <urn:family>",
            FAMILY.replace(
                "ga:order 2 .",
                "ga:order 2; ga:repository <https://github.com/example/tool> .",
            ),
            "several members",
        ),
        (
            "unsupported skin",
            "ga:theme ga:RepositoryTheme; ga:umbrella <urn:family>",
            FAMILY.to_owned(),
            "has no umbrella header",
        ),
    ] {
        let error = match publish(&project(profile, &extra)).await? {
            Ok(_) => panic!("invalid umbrella accepted: {case}"),
            Err(error) => format!("{error:#}"),
        };
        assert!(
            error.contains(expected),
            "{case}: expected {expected:?} in {error}"
        );
    }
    Ok(())
}
