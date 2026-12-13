use {
    anyhow::Result,
    grapharch::publication::{
        app::quick_build::BuildRequest,
        renderers::registry::{PublishOutcome, Publisher},
    },
};

#[tokio::test]
async fn appended_dictionary_resolves_under_snippet_roots_without_becoming_a_page()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        ("site_name: Knowledge\nmarkdown_extensions:\n  - abbr\n  - \
          pymdownx.snippets:\n      base_path: [docs]\n      auto_append: \
          [abbreviations.md]\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Knowledge\n\nAn EKG connects meaning.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/abbreviations.md"),
        ("*[EKG]: Enterprise Knowledge Graph\n").as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  output.path().to_owned(),
        options:
            grapharch::publication::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    source.close()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("superseded")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(
        html.contains("<abbr title=\"Enterprise Knowledge Graph\">EKG</abbr>")
    );
    assert!(
        !publication
            .directory
            .join("abbreviations/index.html")
            .exists()
    );
    Ok(())
}

#[tokio::test]
async fn native_pages_hints_reject_yaml_aliases() -> Result<()> {
    let source = tempfile::tempdir()?;
    async_fs_io::create_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        ("site_name: Knowledge\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Knowledge\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/.pages"),
        ("nav: &menu\n  - index.md\n").as_ref(),
    )
    .await?;
    let result = BuildRequest {
        source:  source.path().to_owned(),
        output:  source.path().join("output"),
        options:
            grapharch::publication::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await;
    assert!(
        result.is_err(),
        "navigation YAML must not expand aliases before checking limits"
    );
    Ok(())
}

#[tokio::test]
async fn authored_robots_txt_is_published_as_is() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        ("site_name: Knowledge\nsite_url: https://example.org/\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Knowledge\n").as_ref(),
    )
    .await?;
    let robots = "User-agent: *\nDisallow: /search/\n";
    async_fs_io::write_bytes(
        source.path().join("docs/robots.txt"),
        (robots).as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  output.path().to_owned(),
        options:
            grapharch::publication::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch::publication::core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("superseded")
    };
    assert_eq!(
        tokio::fs::read_to_string(publication.directory.join("robots.txt"))
            .await?,
        robots
    );
    assert!(publication.directory.join("sitemap.xml").exists());
    Ok(())
}
