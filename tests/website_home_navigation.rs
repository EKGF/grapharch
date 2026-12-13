use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        core::dataset::Dataset,
        renderers::registry::{PublishOutcome, Publisher},
    },
    scraper::{Html, Selector},
};

const CONFIG: &str = r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>.
<urn:p> a ga:Project; ga:target <urn:t>.
<urn:t> a ga:Target; ga:scope <urn:s>; ga:profile <urn:f>;
    ga:renderer ga:WebsiteRenderer; ga:destination "site".
<urn:s> a ga:Scope.
<urn:f> a ga:Profile; ga:layout "documentation".
"#;

#[tokio::test]
async fn root_home_precedes_alphabetical_pages_unless_order_is_explicit()
-> Result<()> {
    for (home_path, hints, expected) in [
        ("README.md", "", vec!["Zulu home", "Alpha guide"]),
        ("index.md", "", vec!["Zulu home", "Alpha guide"]),
        ("landing.md", "permalink: /\n", vec![
            "Zulu home",
            "Alpha guide",
        ]),
        ("README.md", "nav_order: 1000\n", vec![
            "Alpha guide",
            "Zulu home",
        ]),
    ] {
        let input = tempfile::tempdir()?;
        let out = tempfile::tempdir()?;
        async_fs_io::write_bytes(
            input.path().join(home_path),
            (format!("---\ntitle: Zulu home\n{hints}---\n# Zulu home\n"))
                .as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            input.path().join("guide.md"),
            ("# Alpha guide\n").as_ref(),
        )
        .await?;
        let config = input.path().join("project.ttl");
        async_fs_io::write_bytes(&config, (CONFIG).as_ref()).await?;
        let built =
            website::collect(input.path(), &config, "urn:p", "urn:t", 2)
                .await?;
        let archive = out.path().join("kg.nq");
        built.dataset.export(archive.clone()).await?;
        async_fs_io::remove_dir_all(input.path()).await?;
        let restored = Dataset::memory()?;
        restored.import(archive).await?;
        let PublishOutcome::Published(site) = Publisher::new(restored)
            .with_edition(
                grapharch::publication::core::pdf_name::Edition::Default,
            )
            .render(&built.plan, out.path())
            .await?
        else {
            panic!("site failed")
        };
        for path in ["index.html", "guide/index.html"] {
            let html =
                tokio::fs::read_to_string(site.directory.join(path)).await?;
            let document = Html::parse_document(&html);
            let links = Selector::parse(".site-navigation nav a").unwrap();
            let titles: Vec<_> = document
                .select(&links)
                .map(|link| link.text().collect::<String>())
                .collect();
            assert_eq!(
                titles, expected,
                "{home_path} ({hints:?}), {path}"
            );
        }
    }
    Ok(())
}
