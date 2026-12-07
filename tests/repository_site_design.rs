//! Repository facts have canonical pages and survive source removal.
use {
    anyhow::{Context, Result},
    grapharch::publication::{
        dataset::Dataset,
        quick_build::{BuildOptions, BuildRequest},
        render::{PublishOutcome, Publisher},
    },
    scraper::{Html, Selector},
};

#[tokio::test]
async fn repository_topics_render_from_restored_graph_without_overview_duplicates()
-> Result<()> {
    let source = tempfile::tempdir()?;
    for (path,text) in [
        ("Cargo.toml", "[package]\nname=\"pets\"\nversion=\"3.1.4\"\nlicense=\"MIT\"\nrepository=\"https://github.com/example/pets\"\n"),
        ("README.md", "---\ngrapharch:\n  subject: urn:pets:overview\n---\n# Pets\n\n[![Crates](https://img.shields.io/crates/v/pets.svg)](https://crates.io/crates/pets)\n\nPet care. [Legal](#license) and [terms](README.md#license).\n\n## License\n\nCopyright the pet authors. Extra source attribution. See [MIT](LICENSE-MIT).\n\n## Contributing\n\nRead the [guide](CONTRIBUTING.md).\n"),
        ("overview.md", "---\ntitle: Overview\nnav_order: 0\npermalink: /overview/\n---\n# Overview\n\nAn authored guide.\n"),
        ("CONTRIBUTING.md", "# Contributing\n\nRun the pet tests before submitting.\n\n## Development setup\n\nInstall the tools.\n\n## Tests\n\nRun cargo test.\n"),
        ("LICENSE-MIT", "MIT License\n\nCopyright the pet authors.\n"),
    ] { async_fs_io::write_bytes(source.path().join(path), (text).as_ref()).await?; }
    tokio::fs::create_dir(source.path().join(".github")).await?;
    tokio::fs::write(
        source.path().join(".github/repository-profile.toml"),
        "profile = 'example/public'\n",
    )
    .await?;
    let out = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  out.path().join("build"),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = out.path().join("kg.nq");
    dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(site) =
        Publisher::new(restored).render(&plan, out.path()).await?
    else {
        panic!("publication required")
    };
    let issues = tokio::fs::read_to_string(
        site.directory.join("quality-issues-repository.html"),
    )
    .await?;
    assert!(
        issues.contains("Repository settings were not checked in offline mode")
    );
    let home =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    let doc = Html::parse_document(&home);
    let sel = |value: &str| Selector::parse(value).unwrap();
    assert_eq!(
        doc.select(&sel(".project-facts,.brand-version")).count(),
        0
    );
    let footer_docs = doc
        .select(&sel(
            "footer nav[aria-label='Footer documentation'] a"
        ))
        .map(|link| {
            (
                link.value().attr("href").unwrap(),
                link.text().collect::<String>(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(footer_docs, [
        ("", String::from("Documentation home")),
        ("overview/", String::from("Overview")),
    ]);
    assert_eq!(
        doc.select(&sel("footer nav[aria-label='Footer repository']"))
            .count(),
        0
    );
    let article = doc
        .select(&sel("article"))
        .next()
        .unwrap()
        .text()
        .collect::<String>();
    assert!(article.contains("Pet care"));
    assert_eq!(
        doc.select(&sel("article a[href=\"repository/licensing/\"]"))
            .count(),
        2
    );
    assert!(!article.contains("Copyright"), "{article}");
    assert_eq!(
        doc.select(&sel("article img")).count(),
        0,
        "version badges belong to releases"
    );
    let nav = doc
        .select(&sel(".site-navigation"))
        .next()
        .unwrap()
        .text()
        .collect::<String>();
    assert!(!nav.contains("LICENSE-MIT"));
    assert!(!nav.contains("Contributing"));
    for (topic, title) in [
        ("releases", "Releases"),
        ("packages", "Packages & downloads"),
        ("licensing", "Licensing & copyright"),
        ("contributing", "Contributing"),
    ] {
        let text = tokio::fs::read_to_string(
            site.directory
                .join(format!("repository/{topic}/index.html")),
        )
        .await?;
        let page = Html::parse_document(&text);
        assert_eq!(
            page.select(&sel("main h1"))
                .next()
                .unwrap()
                .text()
                .collect::<String>(),
            title
        );
        assert!(text.contains("sidebar-resize.js"));
        assert_eq!(page.select(&sel(".site-footer")).count(), 1);
        let credit = page
            .select(&sel(".site-footer-credit"))
            .next()
            .unwrap()
            .text()
            .collect::<String>();
        assert!(credit.contains(&format!(
            "GraphArch {} at ",
            env!("CARGO_PKG_VERSION")
        )));
        assert!(
            page.select(&sel(".site-footer time[datetime]"))
                .next()
                .is_some()
        );
        let resources = page
            .select(&sel(".repository-resources a"))
            .map(|a| a.text().collect::<String>())
            .collect::<Vec<_>>();
        assert_eq!(
            resources.first().map(String::as_str),
            Some("GitHub")
        );
        assert!(resources.iter().any(|label| label == "crates.io"));
        assert!(!resources.iter().any(|label| label == "PyPI"));
    }
    let license = tokio::fs::read_to_string(
        site.directory.join("repository/licensing/index.html"),
    )
    .await?;
    assert!(license.contains("Copyright the pet authors"));
    assert!(license.contains("Extra source attribution"));
    let contributing = tokio::fs::read_to_string(
        site.directory.join("repository/contributing/index.html"),
    )
    .await?;
    assert!(contributing.contains("Run the pet tests"));
    assert!(
        contributing.contains(">Development setup</h2>"),
        "{contributing}"
    );
    assert!(
        contributing.contains(">Tests</h2>"),
        "{contributing}"
    );
    assert!(
        tokio::fs::read_to_string(site.directory.join("sidebar-resize.js"))
            .await?
            .contains("localStorage")
    );
    #[derive(serde::Deserialize)]
    struct SearchRecord {
        route: String,
        text:  String,
    }
    let index: Vec<SearchRecord> = serde_json::from_str(
        &tokio::fs::read_to_string(site.directory.join("search-index.json"))
            .await?,
    )?;
    let contribution = index
        .iter()
        .find(|record| record.route == "repository/contributing/")
        .expect("canonical contribution search result");
    assert!(contribution.text.contains("Run the pet tests"));
    assert!(index.iter().any(|record| {
        record.route == "repository/licensing/" &&
            record.text.contains("Extra source attribution")
    }));
    Ok(())
}

#[tokio::test]
async fn authored_credits_and_history_live_in_repository() -> Result<()> {
    let source = tempfile::tempdir()?;
    for (path, text) in [
        (
            "Cargo.toml",
            "[package]\nname='credits'\nversion='1.0.0'\n",
        ),
        ("README.md", "# Credits example\n"),
        (
            "docs/about/index.md",
            "# About\n\nProject background.",
        ),
        (
            "docs/about/author/index.md",
            "# Authors\n\nPublication authors.",
        ),
        (
            "docs/about/author/writer.md",
            "# Example Writer\n\nWrote the specification.",
        ),
        (
            "docs/about/contributors.md",
            "# Contributors\n\n[Example Writer](author/writer.md) and Review \
             Person.",
        ),
        (
            "docs/about/history.md",
            "# History\n\nFirst working-group draft.",
        ),
    ] {
        let path = source.path().join(path);
        async_fs_io::ensure_dir(path.parent().unwrap()).await?;
        async_fs_io::write_bytes(path, text.as_bytes()).await?;
    }
    let out = tempfile::tempdir()?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().into(),
        output:  out.path().join("build"),
        options: BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(site) =
        Publisher::new(dataset).render(&plan, out.path()).await?
    else {
        panic!("publication required")
    };
    for (route, text) in [
        ("repository", "Project background."),
        ("repository/authors", "Wrote the specification."),
        ("repository/contributors", "Review Person."),
        ("repository/history", "First working-group draft."),
    ] {
        let page = tokio::fs::read_to_string(
            site.directory.join(route).join("index.html"),
        )
        .await?;
        assert!(page.contains(text), "{route}");
        assert!(page.contains("repository/authors/"), "{route}");
    }
    let home =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    assert!(!home.contains(">About</a>"));
    Ok(())
}

#[tokio::test]
async fn publication_authors_do_not_depend_on_github_commit_activity()
-> Result<()> {
    let source = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("docs")).await?;
    for (file, content) in [
        ("Cargo.toml", "[package]\nname='credits'\nversion='1.0.0'\nrepository='https://github.com/example/credits'\n"),
        ("docs/index.md", "# Publication\n\nProject materials.\n"),
        ("people.ttl", r#"
            @prefix ga: <https://ekgf.org/ontology/grapharch#> .
            @prefix dct: <http://purl.org/dc/terms/> .
            @prefix prov: <http://www.w3.org/ns/prov#> .
            <urn:editorial-author> dct:title "Editorial Author" .
            <https://github.com/example-committer> dct:title "Repository Committer" .
            <urn:activity> a ga:RepositoryContribution ;
                ga:contributionTo <https://github.com/example/credits> ;
                prov:agent <https://github.com/example-committer> ;
                ga:commitCount 4 .
        "#),
        ("project.ttl", r#"
            @prefix ga: <https://ekgf.org/ontology/grapharch#> .
            <urn:project> a ga:Project ; ga:contentSource "docs" ;
                ga:collector <urn:credits> ; ga:target <urn:site>, <urn:spec> .
            <urn:credits> a ga:CollectorUse ; ga:source "people.ttl" ;
                ga:collectorType ga:RdfFileCollector .
            <urn:site> a ga:Target ; ga:scope <urn:scope> ; ga:profile <urn:profile> ;
                ga:renderer ga:WebsiteRenderer ; ga:destination "site" .
            <urn:spec> a ga:Target ; ga:scope <urn:scope> ; ga:profile <urn:profile> ;
                ga:renderer ga:WebsiteRenderer ; ga:destination "spec" ;
                ga:author <urn:editorial-author> .
            <urn:scope> a ga:Scope .
            <urn:profile> a ga:Profile .
        "#),
    ] {
        async_fs_io::write_bytes(source.path().join(file), content.as_bytes()).await?;
    }
    let built = grapharch::publication::website::collect(
        source.path(),
        &source.path().join("project.ttl"),
        "urn:project",
        "urn:site",
        2,
    )
    .await?;
    let out = tempfile::tempdir()?;
    let PublishOutcome::Published(site) = Publisher::new(built.dataset)
        .render(&built.plan, out.path())
        .await?
    else {
        panic!("publication required")
    };
    let authors = tokio::fs::read_to_string(
        site.directory.join("repository/authors/index.html"),
    )
    .await
    .context("Repository Authors page")?;
    let contributors = tokio::fs::read_to_string(
        site.directory.join("repository/contributors/index.html"),
    )
    .await
    .context("Repository Contributors page")?;
    assert!(authors.contains("Editorial Author"));
    assert!(!authors.contains("Repository Committer"));
    assert!(contributors.contains("Repository Committer"));
    assert!(contributors.contains("https://github.com/example-committer"));
    Ok(())
}
