//! An authored `ga:navigationRegion "footer"` tree renders its column
//! headings and links in every layout, and a region that resolves to no
//! entries fails publication by name instead of disappearing.
use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

fn config(theme: &str, footer_entries: &str) -> String {
    format!(
        r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "Columns"; ga:target <urn:target> .
<urn:scope> a ga:Scope .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer ga:WebsiteRenderer; ga:destination "site" .
<urn:profile> a ga:Profile; {theme} ga:navigation <urn:footer> .
<urn:footer> a ga:Navigation; dct:title "Footer"; ga:navigationRegion "footer"{footer_entries} .
<urn:learn> a ga:NavigationEntry; dct:title "Learn"; ga:order 1 .
<urn:guide-entry> a ga:NavigationEntry; ga:page <urn:guide>; ga:parentEntry <urn:learn>; ga:order 1; dct:title "Guide" .
<urn:more> a ga:NavigationEntry; dct:title "More"; ga:order 2 .
<urn:elsewhere> a ga:NavigationEntry; ga:url "https://example.org/"; ga:parentEntry <urn:more>; ga:order 1; dct:title "Elsewhere" .
"#
    )
}

const COLUMNS: &str = "; ga:navigationEntry <urn:learn>, <urn:guide-entry>, \
                       <urn:more>, <urn:elsewhere>";

async fn render(config: &str) -> Result<(tempfile::TempDir, String)> {
    let source = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (config).as_ref()).await?;
    for (path, title, id) in [
        ("index.md", "Home", "urn:home"),
        ("guide.md", "Guide", "urn:guide"),
    ] {
        async_fs_io::write_bytes(
            source.path().join(path),
            (format!(
                "---\ntitle: {title}\ngrapharch:\n  subject: {id}\n---\n# \
                 {title}\n\nText.\n"
            ))
            .as_ref(),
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
    let PublishOutcome::Published(result) = Publisher::new(restored)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("published")
    };
    let html =
        tokio::fs::read_to_string(result.directory.join("index.html")).await?;
    Ok((out, html))
}

/// Column headings and their links, read only from the page footer.
fn footer_columns(html: &str) -> Vec<(String, Vec<(String, String)>)> {
    let document = scraper::Html::parse_document(html);
    let column = scraper::Selector::parse(".footer-navigation-column").unwrap();
    let heading = scraper::Selector::parse("h2").unwrap();
    let link = scraper::Selector::parse("a").unwrap();
    document
        .select(&column)
        .map(|column| {
            (
                column
                    .select(&heading)
                    .next()
                    .map(|h| h.text().collect())
                    .unwrap_or_default(),
                column
                    .select(&link)
                    .map(|a| {
                        (
                            a.text().collect(),
                            a.value().attr("href").unwrap_or("").to_owned(),
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

fn expected() -> Vec<(String, Vec<(String, String)>)> {
    vec![
        ("Learn".into(), vec![(
            "Guide".into(),
            "guide/".into(),
        )]),
        ("More".into(), vec![(
            "Elsewhere".into(),
            "https://example.org/".into(),
        )]),
    ]
}

#[tokio::test]
async fn footer_columns_render_in_the_repository_layout() -> Result<()> {
    let (_out, html) = render(&config("", COLUMNS)).await?;
    assert_eq!(footer_columns(&html), expected(), "{html}");
    Ok(())
}

#[tokio::test]
async fn footer_columns_render_in_the_documentation_layout() -> Result<()> {
    let (_out, html) =
        render(&config("ga:theme ga:ReaderTheme;", COLUMNS)).await?;
    assert_eq!(footer_columns(&html), expected(), "{html}");
    Ok(())
}

#[tokio::test]
async fn a_navigation_region_without_entries_is_named_in_the_error()
-> Result<()> {
    let error = render(&config("", "")).await.expect_err("empty region");
    let message = format!("{error:#}");
    assert!(
        message.contains("footer") && message.contains("no entries"),
        "{message}"
    );
    Ok(())
}
