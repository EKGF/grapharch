//! A back-to-top control that is keyboard reachable, hidden until the reader
//! has scrolled, and jumps instead of animating when motion is reduced.
use {
    anyhow::Result,
    grapharch::{
        app::website,
        registry::renderers::{PublishOutcome, Publisher},
    },
    scraper::{Html, Selector},
};

#[tokio::test]
async fn pages_offer_an_accessible_back_to_top_control() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        (format!("# Long page\n\n{}", "Paragraph.\n\n".repeat(200))).as_ref(),
    )
    .await?;
    let config = source.path().join("project.ttl");
    async_fs_io::write_bytes(
        &config, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:target <urn:t>. <urn:t> a ga:Target;ga:scope <urn:s>;ga:profile <urn:f>;ga:renderer ga:WebsiteRenderer;ga:destination "site". <urn:s> a ga:Scope. <urn:f> a ga:Profile."#).as_ref())
    .await?;
    let built =
        website::collect(source.path(), &config, "urn:p", "urn:t", 2).await?;
    let PublishOutcome::Published(site) = Publisher::new(built.dataset.clone())
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("HTML failed")
    };
    let html =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    let document = Html::parse_document(&html);
    let button = document
        .select(&Selector::parse("button.back-to-top").unwrap())
        .next()
        .expect("back-to-top control");
    assert_eq!(button.value().attr("type"), Some("button"));
    assert!(
        button.value().attr("hidden").is_some(),
        "hidden until scrolled"
    );
    assert_eq!(
        button.text().collect::<String>().trim(),
        "Back to top"
    );
    let icon = button
        .select(&Selector::parse("svg").unwrap())
        .next()
        .expect("arrow");
    assert_eq!(icon.value().attr("aria-hidden"), Some("true"));
    assert!(html.contains("graphArch.backToTop()"));
    let script =
        tokio::fs::read_to_string(site.directory.join("grapharch.js")).await?;
    assert!(
        script.contains("prefers-reduced-motion"),
        "script respects motion"
    );
    let css =
        tokio::fs::read_to_string(site.directory.join("style.css")).await?;
    assert!(css.contains(".back-to-top"));
    assert!(css.contains(".back-to-top:focus-visible"));
    Ok(())
}
