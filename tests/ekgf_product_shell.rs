use {
    anyhow::Result,
    grapharch::publication::{
        app::website,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

#[tokio::test]
async fn ekgf_products_share_the_same_community_shell() -> Result<()> {
    let mut expected = None;
    for (name, pdf, marketing) in [
        ("DPROD", "dprod.pdf", true),
        ("GraphArch", "grapharch.pdf", true),
        ("EKG Method", "ekg-method.pdf", false),
        ("EKG Catalog", "ekg-catalog.pdf", false),
        (
            "EKG Maturity Model",
            "ekg-maturity-model.pdf",
            false,
        ),
        ("EKG Principles", "ekg-principles.pdf", false),
        ("EKG Ontologies", "ekg-ontologies.pdf", false),
    ] {
        let source = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        let definitions = source.path().join("project.ttl");
        let style = if marketing {
            "EkgfProjectTheme"
        } else {
            "EkgfTheme"
        };
        let layout = if marketing {
            ""
        } else {
            "; ga:layout \"documentation\""
        };
        async_fs_io::write_bytes(&definitions, (format!(r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
<urn:project> a ga:Project; dct:title "{name}"; ga:target <urn:target> .
<urn:target> a ga:Target; ga:scope <urn:scope>; ga:profile <urn:profile>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:scope> a ga:Scope . <urn:profile> a ga:Profile; ga:theme ga:{style} {layout} .
"#)).as_ref()).await?;
        async_fs_io::write_bytes(
            source.path().join("index.md"),
            (format!("# {name}\n\nProduct-owned content.\n")).as_ref(),
        )
        .await?;
        let built = website::collect(
            source.path(),
            &definitions,
            "urn:project",
            "urn:target",
            2,
        )
        .await?;
        let PublishOutcome::Published(publication) =
            Publisher::new(built.dataset)
                .with_edition(
                    grapharch::publication::core::pdf_name::Edition::Default,
                )
                .render(&built.plan, output.path())
                .await?
        else {
            panic!("published")
        };
        let html =
            tokio::fs::read_to_string(publication.directory.join("index.html"))
                .await?;
        let doc = scraper::Html::parse_document(&html);
        let logos = scraper::Selector::parse(
            "a.identity-mark[href='https://www.omg.org/'] img",
        )
        .unwrap();
        let mut marks = doc.select(&logos).peekable();
        assert!(marks.peek().is_some(), "{name} OMG identity mark");
        for mark in marks {
            let route = mark.value().attr("src").expect("logo source");
            let svg =
                tokio::fs::read_to_string(publication.directory.join(route))
                    .await?;
            assert!(
                svg.contains("(prefers-color-scheme: dark)"),
                "{name}"
            );
            assert!(
                svg.contains("fill: #E6E8EA"),
                "{name} dark wordmark"
            );
            assert!(
                svg.contains("fill=\"#010101\""),
                "{name} light wordmark"
            );
        }

        // Every EKGF product shares the umbrella strip and the site bar's
        // controls; only the site title and sections are its own.
        let strip = doc
            .select(&scraper::Selector::parse("header .umbrella-bar").unwrap())
            .next()
            .expect("every EKGF product uses the shared umbrella strip")
            .inner_html();
        let community = doc
            .select(
                &scraper::Selector::parse("header .site-bar .site-links")
                    .unwrap(),
            )
            .next()
            .expect("every EKGF product uses the shared site bar controls");
        let pdf_selector = scraper::Selector::parse(
            "a.site-pdf-download[type='application/pdf']:not([download])",
        )
        .unwrap();
        let mut downloads = community.select(&pdf_selector);
        let download = downloads.next().expect("project PDF download");
        assert_eq!(
            download.value().attr("href"),
            Some(pdf),
            "{name} PDF"
        );
        assert!(
            downloads.next().is_none(),
            "{name} duplicate PDF link"
        );
        assert_eq!(publication.manifest.pdf.as_deref(), Some(pdf));
        assert!(
            async_fs_io::metadata(publication.directory.join(pdf))
                .await?
                .is_file()
        );
        // Normalize the project-specific destination before comparing the
        // complete shared shell, including the open and download controls.
        let controls = community
            .select(&scraper::Selector::parse("span.site-pdf").unwrap())
            .next()
            .expect("PDF controls");
        let download_html = controls.html();
        let shared_download = download_html.replace(
            &format!(r#"href="{pdf}""#),
            r#"href="project.pdf""#,
        );
        assert_eq!(
            shared_download.matches(r#"href="project.pdf""#).count(),
            2,
            "{name} PDF open and download controls"
        );
        assert_ne!(download_html, shared_download);
        let community = format!(
            "{strip}{}",
            community.inner_html().replacen(
                &download_html,
                &shared_download,
                1
            )
        );
        let footer = doc
            .select(&scraper::Selector::parse(".site-footer").unwrap())
            .next()
            .expect("shared footer")
            .inner_html();
        assert!(community.contains("About"));
        assert!(community.contains("color-scheme-toggle"));
        assert!(html.contains(name));
        if let Some((header, previous_footer)) = &expected {
            assert_eq!(&community, header, "{name} header");
            assert_eq!(&footer, previous_footer, "{name} footer");
        } else {
            expected = Some((community, footer));
        }
    }
    Ok(())
}

#[tokio::test]
async fn authored_landing_and_documentation_share_one_theme() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:p> a ga:Project; ga:target <urn:t> .
<urn:t> a ga:Target; ga:scope <urn:s>; ga:profile <urn:f>; ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>; ga:destination "site" .
<urn:s> a ga:Scope . <urn:f> a ga:Profile; ga:theme ga:EkgfTheme; ga:layout "documentation" .
"#).as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("index.md"),
        ("---\ngrapharch:\n  hero: landing\n  feature_sections: \
          [benefits]\n---\n# Product\n\nShared introduction.\n\n## \
          Benefits\n\n### One source\n\nMany outputs.\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("guide.md"),
        ("# Guide\n\nDetailed instructions.\n").as_ref(),
    )
    .await?;
    let built =
        website::collect(source.path(), &definitions, "urn:p", "urn:t", 2)
            .await?;
    let archive = output.path().join("graph.nq");
    built.dataset.export(archive.clone()).await?;
    source.close()?;
    let dataset = grapharch::publication::core::dataset::Dataset::memory()?;
    dataset.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&built.plan, output.path())
        .await?
    else {
        panic!("published")
    };
    let home =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    let guide = tokio::fs::read_to_string(
        publication.directory.join("guide/index.html"),
    )
    .await?;
    assert!(home.contains("project-hero-landing"));
    assert!(home.contains("project-section-features"));
    assert!(!guide.contains("project-hero-landing"));
    assert!(guide.contains("class=\"site-navigation\""));
    for html in [&home, &guide] {
        assert!(html.contains("umbrella-bar"));
        assert!(html.contains("site-footer"));
    }
    Ok(())
}
