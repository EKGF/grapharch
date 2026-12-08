use {
    anyhow::Result,
    grapharch::publication::{
        render::{PublishOutcome, Publisher},
        website,
    },
    scraper::{Html, Selector},
};

const CONFIG: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:p> a ga:Project; dct:title "Test project"; ga:target <urn:t> .
<urn:t> a ga:Target; ga:scope <urn:s>; ga:profile <urn:f>;
    ga:renderer ga:WebsiteRenderer; ga:destination "site" .
<urn:s> a ga:Scope .
<urn:f> a ga:Profile; ga:layout "sectioned"; ga:theme THEME;
    ga:breadcrumbs ENABLED; ga:navigation <urn:nav> .
<urn:nav> a ga:Navigation; dct:title "Test chapters"; ga:navigationRegion "primary";
    ga:navigationEntry <urn:tab>, <urn:guide-entry> .
<urn:tab> a ga:NavigationEntry; dct:title "Documentation"; ga:order 1;
    ga:page <urn:usage> .
<urn:guide-entry> a ga:NavigationEntry; ga:parentEntry <urn:tab>; ga:order 1;
    ga:page <urn:guide> .
"#;

#[tokio::test]
async fn interior_pages_have_breadcrumbs_when_enabled() -> Result<()> {
    for theme in ["ga:EkgfTheme", "ga:RepositoryTheme"] {
        for enabled in [true, false] {
            let source = tempfile::tempdir()?;
            let output = tempfile::tempdir()?;
            let configuration = source.path().join("project.ttl");
            async_fs_io::write_bytes(
                &configuration,
                CONFIG
                    .replace("THEME", theme)
                    .replace("ENABLED", &enabled.to_string())
                    .as_bytes(),
            )
            .await?;
            for (file, title, route, id) in [
                ("index.md", "Home", "/", "urn:home"),
                ("usage.md", "Usage", "/usage/", "urn:usage"),
                ("guide.md", "Guide", "/guide/", "urn:guide"),
            ] {
                async_fs_io::write_bytes(
                    source.path().join(file),
                    format!(
                        "---\ntitle: {title}\npermalink: \
                         {route}\ngrapharch:\n  subject: {id}\n---\n# \
                         {title}\n\nPage content.\n"
                    )
                    .as_bytes(),
                )
                .await?;
            }
            let collected = website::collect(
                source.path(),
                &configuration,
                "urn:p",
                "urn:t",
                2,
            )
            .await?;
            let PublishOutcome::Published(publication) =
                Publisher::new(collected.dataset)
                    .with_edition(
                        grapharch::publication::pdf_name::Edition::Default,
                    )
                    .render(&collected.plan, output.path())
                    .await?
            else {
                panic!("website publication expected")
            };
            let selector =
                Selector::parse("main nav[aria-label='Breadcrumb']").unwrap();
            for route in [
                "usage/index.html",
                "guide/index.html",
                "provenance.html",
                "index.html",
            ] {
                let html = tokio::fs::read_to_string(
                    publication.directory.join(route),
                )
                .await?;
                let document = Html::parse_document(&html);
                assert_eq!(
                    document.select(&selector).count(),
                    usize::from(enabled && route != "index.html"),
                    "{theme}, breadcrumbs={enabled}, {route}",
                );
            }
        }
    }
    Ok(())
}
