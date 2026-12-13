//! A named website theme is independent of the input command and facts
//! collected.
use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
    scraper::{Html, Selector},
};

async fn render(owner: &str, theme: Option<&str>) -> Result<String> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let config = source.path().join("project.ttl");
    let facts = if owner == "with-facts" {
        "<urn:p> ga:softwareProject <urn:software> . <urn:software> <https://schema.org/softwareVersion> \"1.0.0\" ."
    } else {
        ""
    };
    let chrome = if owner == "chrome" {
        r#"
<urn:profile> ga:primaryNavigation false; ga:siteSearch false; ga:navigation <urn:footer-nav> .
<urn:footer-nav> a ga:Navigation; dct:title "Project resources"; ga:navigationRegion "footer"; ga:navigationEntry <urn:support> .
<urn:support> a ga:NavigationEntry; dct:title "Support this project"; ga:url "https://example.org/support/"; ga:order 1 .
"#
    } else {
        ""
    };
    let theme = theme
        .map(|name| {
            if name.contains(':') {
                format!("; ga:theme <{name}>")
            } else {
                format!("; ga:theme ga:{name}")
            }
        })
        .unwrap_or_default();
    async_fs_io::write_bytes(&config, (format!(r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:p> a ga:Project; dct:title "Example"; ga:repository <https://github.com/{owner}/example>; ga:target <urn:site> .
<urn:site> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile {theme} .
<https://github.com/custom-org> ga:defaultWebsiteTheme ga:ReaderTheme .
{facts}
{chrome}
"#)).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"), (if owner == "with-hero" {
            "---\ngrapharch:\n  hero: introduction\n---\n# Example\n\nA \
             guide.\n"
        } else if owner == "with-remote-image" {
            "# Example\n\n[![Package version](https://img.shields.io/badge/version-1.0-blue)](https://example.org/package)\n"
        } else {
            "# Example\n\nA guide.\n"
        }).as_ref())
    .await?;
    let built =
        website::collect(source.path(), &config, "urn:p", "urn:site", 2)
            .await?;
    let archive = output.path().join("kg.nq");
    built.dataset.export(archive.clone()).await?;
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("site required")
    };
    let pdf = site.manifest.pdf.as_deref().expect("website PDF");
    let expected = if owner == "with-facts" {
        "with-facts-example-1.0.0.pdf".to_owned()
    } else {
        format!("{}-example.pdf", owner.to_ascii_lowercase())
    };
    assert_eq!(pdf, expected);
    assert!(site.manifest.files.iter().any(|file| file == pdf));
    let bytes = tokio::fs::read(site.directory.join(pdf)).await?;
    assert!(bytes.starts_with(b"%PDF-"));
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    let page = Html::parse_document(&html);
    if theme.ends_with("EkgfSiteTheme") {
        // The ekgf.org theme omits the companion PDF control.
        return Ok(html);
    }
    let download =
        Selector::parse("header a[type='application/pdf'][download]").unwrap();
    assert_eq!(
        page.select(&download)
            .next()
            .and_then(|link| link.value().attr("href")),
        Some(pdf)
    );
    Ok(html)
}

/// Every theme renders one footer whose last line is the GraphArch credit.
#[tokio::test]
async fn every_theme_footer_ends_with_the_grapharch_credit() -> Result<()> {
    let last_line =
        Selector::parse("footer.site-footer .site-footer-notes > :last-child")
            .unwrap();
    for theme in [
        "RepositoryTheme",
        "ReaderTheme",
        "EkgfTheme",
        "EkgfDocumentationTheme",
        "EkgfProjectTheme",
        "EkgfSiteTheme",
    ] {
        for owner in ["EKGF", "chrome"] {
            let html = render(owner, Some(theme)).await?;
            let page = Html::parse_document(&html);
            assert_eq!(
                page.select(&Selector::parse("footer").unwrap()).count(),
                1,
                "{theme}/{owner}: one footer"
            );
            let footer = page
                .select(&Selector::parse("footer.site-footer").unwrap())
                .next()
                .unwrap_or_else(|| panic!("{theme}/{owner}: site footer"));
            let credit = page
                .select(&last_line)
                .next()
                .unwrap_or_else(|| panic!("{theme}/{owner}: footer notes"));
            assert!(
                credit.value().has_class(
                    "site-footer-credit",
                    scraper::CaseSensitivity::CaseSensitive
                ),
                "{theme}/{owner}: the credit is the last line"
            );
            let text = credit.text().collect::<String>();
            assert!(
                text.starts_with("Generated by GraphArch") &&
                    text.ends_with("Provenance"),
                "{theme}/{owner}: {text}"
            );
            assert!(
                footer
                    .text()
                    .collect::<String>()
                    .trim_end()
                    .ends_with("Provenance"),
                "{theme}/{owner}: nothing follows the credit"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn every_ekgf_website_theme_enables_the_content_edge_rule() -> Result<()>
{
    for theme in ["EkgfTheme", "EkgfDocumentationTheme", "EkgfProjectTheme"] {
        let html = render("EKGF", Some(theme)).await?;
        let document = Html::parse_document(&html);
        assert!(
            document
                .select(
                    &Selector::parse("body[data-content-edge-rule]").unwrap()
                )
                .next()
                .is_some(),
            "{theme} must preserve the EKGF content edge rule"
        );
    }
    let html = render("another-org", Some("RepositoryTheme")).await?;
    assert!(!html.contains(" data-content-edge-rule"));
    Ok(())
}

#[tokio::test]
async fn configured_repository_theme_uses_the_modern_shell_without_software_facts()
-> Result<()> {
    let html = render("EKGF", Some("RepositoryTheme")).await?;
    let doc = Html::parse_document(&html);
    assert_eq!(
        doc.select(&Selector::parse(".repository-site").unwrap())
            .count(),
        1
    );
    assert_eq!(
        doc.select(&Selector::parse(".repository-footer").unwrap())
            .count(),
        1
    );
    assert!(html.contains("sidebar-resize.js"));
    assert!(html.contains("class=\"repository-resources\""));
    let resources = doc
        .select(&Selector::parse(".repository-resources a").unwrap())
        .next()
        .unwrap();
    assert_eq!(
        resources.text().collect::<String>().trim(),
        "GitHub"
    );
    assert!(
        !html.contains("href=\"repository/releases/\""),
        "no invented software facts"
    );
    assert!(html.contains(
        "content=\"https://ekgf.org/ontology/grapharch#RepositoryTheme\""
    ));
    Ok(())
}

#[tokio::test]
async fn default_theme_follows_known_github_owner_and_explicit_selection_wins()
-> Result<()> {
    for (owner, explicit, expected) in [
        ("eKgF", None, "EkgfDocumentationTheme"),
        ("legra-ai", None, "RepositoryTheme"),
        ("another-org", None, "RepositoryTheme"),
        ("custom-org", None, "ReaderTheme"),
        ("EKGF", Some("ReaderTheme"), "ReaderTheme"),
        ("EKGF", Some("RepositoryTheme"), "RepositoryTheme"),
        (
            "legra-ai",
            Some("EkgfDocumentationTheme"),
            "EkgfDocumentationTheme",
        ),
    ] {
        let html = render(owner, explicit).await?;
        assert!(html.contains(&format!("name=\"grapharch-theme\" content=\"https://ekgf.org/ontology/grapharch#{expected}\"")), "{owner}: {expected}");
    }
    Ok(())
}

#[tokio::test]
async fn unknown_explicit_theme_fails_instead_of_using_the_owner_default() {
    let error = render("EKGF", Some("urn:missing:theme")).await.unwrap_err();
    assert!(
        format!("{error:#}").contains("not a declared ga:Theme"),
        "{error:#}"
    );
}

#[tokio::test]
async fn automatic_build_selects_the_same_named_repository_theme() -> Result<()>
{
    use grapharch::publication::app::quick_build::{
        BuildOptions,
        BuildRequest,
    };
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::write_bytes(source.path().join("Cargo.toml"), ("[package]\nname=\"theme-example\"\nversion=\"1.0.0\"\nrepository=\"https://github.com/legra-ai/theme-example\"\n").as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("README.md"),
        ("# Theme example\n\nA guide.\n").as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  output.path().into(),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(site) =
        Publisher::new(dataset).render(&plan, output.path()).await?
    else {
        panic!("site required")
    };
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    assert_eq!(
        site.manifest.pdf.as_deref(),
        Some("legra-ai-theme-example-1.0.0.pdf")
    );
    assert!(html.contains("class=\"repository-site\""));
    assert!(html.contains("name=\"grapharch-theme\" content=\"https://ekgf.org/ontology/grapharch#RepositoryTheme\""));
    Ok(())
}

#[tokio::test]
async fn reader_print_theme_uses_repository_website_chrome() -> Result<()> {
    let html = render("with-facts", Some("ReaderTheme")).await?;
    assert!(html.contains("class=\"repository-site\""));
    assert!(html.contains("name=\"grapharch-theme\" content=\"https://ekgf.org/ontology/grapharch#ReaderTheme\""));
    let page = Html::parse_document(&html);
    let repository =
        Selector::parse("header .repository-tabs a[href='repository/']")
            .unwrap();
    assert_eq!(page.select(&repository).count(), 1);
    let footer_topics =
        Selector::parse("footer a[href^='repository/']").unwrap();
    assert_eq!(page.select(&footer_topics).count(), 0);
    Ok(())
}

#[tokio::test]
async fn the_repository_theme_preserves_authored_hero_presentation()
-> Result<()> {
    let html = render("with-hero", Some("RepositoryTheme")).await?;
    let doc = Html::parse_document(&html);
    assert_eq!(
        doc.select(&Selector::parse("main h1").unwrap()).count(),
        1
    );
    assert_eq!(
        doc.select(&Selector::parse(".project-hero").unwrap())
            .count(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn the_repository_theme_keeps_authored_footer_navigation() -> Result<()> {
    let html = render("chrome", Some("RepositoryTheme")).await?;
    assert!(html.contains("Support this project"));
    Ok(())
}

#[tokio::test]
async fn the_repository_theme_honors_chrome_opt_outs() -> Result<()> {
    let html = render("chrome", Some("RepositoryTheme")).await?;
    let doc = Html::parse_document(&html);
    for selector in [".repository-tabs", ".site-search-open"] {
        assert_eq!(
            doc.select(&Selector::parse(selector).unwrap()).count(),
            0,
            "{selector}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn offline_website_keeps_remote_badges_and_publishes_a_pdf() -> Result<()>
{
    let html = render("with-remote-image", None).await?;
    assert!(html.contains("https://img.shields.io/badge/version-1.0-blue"));
    Ok(())
}
