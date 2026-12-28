use {
    anyhow::Result,
    grapharch::{
        app::quick_build::BuildRequest,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
};

#[tokio::test]
async fn mkdocs_nested_navigation_survives_source_removal() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("manual/guide")).await?;
    async_fs_io::write_bytes(source.path().join("mkdocs.yml"), ("site_name: Orchard handbook\nsite_description: Growing fruit\nsite_url: https://example.org/orchard/\ndocs_dir: manual\ntheme: material\nplugins: [search]\nmarkdown_extensions: [admonition, tables, footnotes]\nnav:\n  - Welcome: index.md\n  - Growing:\n      - Pruning: guide/pruning.md\n      - Revisit: guide/pruning.md\n  - Reference: https://example.org/reference\n").as_ref()).await?;
    async_fs_io::write_bytes(
        source.path().join("manual/index.md"),
        ("# Orchard\n\nRead [pruning](guide/pruning.md).\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("manual/guide/pruning.md"),
        ("# Pruning\n\n!!! note\n    Keep healthy branches.\n").as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("source.nq");
    dataset.export(archive.clone()).await?;
    let retained = tokio::fs::read_to_string(&archive).await?;
    assert!(retained.contains("site_name: Orchard handbook\\n"));
    assert!(retained.contains("mkdocs-presentation-substitution"));
    source.close()?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let PublishOutcome::Published(publication) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("superseded")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(html.contains("Orchard handbook"));
    assert!(html.contains("name=\"description\" content=\"Growing fruit\""));
    assert!(
        html.contains(
            "rel=\"canonical\" href=\"https://example.org/orchard/\""
        )
    );
    assert!(html.contains("Growing"));
    assert!(html.contains("Revisit"));
    assert!(html.contains("https://example.org/reference"));
    assert!(!html.contains("manual/guide/pruning/"));
    assert!(
        publication
            .directory
            .join("guide/pruning/index.html")
            .exists()
    );
    Ok(())
}

#[tokio::test]
async fn mkdocs_rejects_unsupported_execution_and_invalid_paths() -> Result<()>
{
    for (extra, expected) in [
        ("theme: [material]\n", "theme must"),
        ("use_directory_urls: bananas\n", "must be true"),
        ("site_url: ftp://example.org/\n", "HTTP(S)"),
        (
            // An unknown tag is dropped, leaving no valid theme.
            "theme: !!python/object/apply:os.system ['touch BAD']\n",
            "theme must",
        ),
        (
            "docs_dir: ../outside\n",
            "relative without traversal",
        ),
        (
            "markdown_extensions:\n  - pymdownx.superfences:\n      \
             custom_fences: [{name: unknown}]\n",
            "custom_fences",
        ),
    ] {
        let source = tempfile::tempdir()?;
        async_fs_io::create_dir(source.path().join("docs")).await?;
        async_fs_io::write_bytes(
            source.path().join("docs/index.md"),
            ("# Home\n").as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            source.path().join("mkdocs.yml"),
            (format!("site_name: Fixture\n{extra}")).as_ref(),
        )
        .await?;
        let result = BuildRequest {
            source:  source.path().to_owned(),
            output:  Some(source.path().join("output")),
            options: grapharch::app::quick_build::BuildOptions::offline(),
        }
        .collect()
        .await;
        let error = result.err().expect("unsupported settings must fail");
        assert!(
            format!("{error:#}").contains(expected),
            "{extra}: {error:#}"
        );
        assert!(!source.path().join("BAD").exists());
    }
    Ok(())
}

#[tokio::test]
async fn mkdocs_native_metadata_and_default_directory_navigation() -> Result<()>
{
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("docs/guide")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yaml"),
        ("site_name: Orchard\nsite_author: Alice & Bob\ntheme: mkdocs\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("title: Welcome home\n\n# Orchard\n\nStart growing.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/guide/pruning.md"),
        ("title: Keeping trees healthy\n\n# Pruning\n\nCare.\n").as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("superseded")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(html.contains("Welcome home"));
    assert!(html.contains("Keeping trees healthy"));
    assert!(!html.contains("title: Welcome"));
    let document = scraper::Html::parse_document(&html);
    let links = scraper::Selector::parse(".primary-navigation a").unwrap();
    assert_eq!(
        document
            .select(&links)
            .next()
            .unwrap()
            .text()
            .collect::<String>(),
        "Welcome home"
    );
    Ok(())
}

#[tokio::test]
async fn mkdocs_snippets_and_abbreviation_dictionary_use_explicit_roots()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        ("site_name: Knowledge\nmarkdown_extensions:\n  - abbr\n  - \
          pymdownx.snippets:\n      base_path: ['.', docs]\n      \
          check_paths: true\n      auto_append: [abbreviations.md]\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Knowledge\n\n--8<-- \"shared.md\"\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("shared.md"),
        ("An EKG connects meaning.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("abbreviations.md"),
        ("*[EKG]: Enterprise Knowledge Graph\n").as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    source.close()?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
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
    assert!(html.contains("connects meaning"));
    Ok(())
}

#[tokio::test]
async fn explicit_grapharch_configuration_precedes_mkdocs_even_when_invalid()
-> Result<()> {
    for name in ["grapharch.ttl", "project.ttl", ".grapharch/project.ttl"] {
        let source = tempfile::tempdir()?;
        async_fs_io::ensure_dir(source.path().join("docs")).await?;
        async_fs_io::ensure_dir(source.path().join(".grapharch")).await?;
        async_fs_io::write_bytes(
            source.path().join("docs/index.md"),
            ("# Valid Markdown\n").as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            source.path().join("mkdocs.yml"),
            ("site_name: MkDocs must not win\n").as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            source.path().join(name),
            ("@prefix this is not Turtle").as_ref(),
        )
        .await?;
        let result = BuildRequest {
            source:  source.path().to_owned(),
            output:  Some(source.path().join("output")),
            options: grapharch::app::quick_build::BuildOptions::offline(),
        }
        .collect()
        .await;
        assert!(
            result.is_err(),
            "invalid explicit {name} must not fall back to MkDocs"
        );
    }
    Ok(())
}

#[tokio::test]
async fn mkdocs_navigation_anchors_and_source_boundary_are_checked()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Home\n\n## Fruit\n\nTrees.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("broken.ttl"),
        ("not RDF and outside docs_dir").as_ref(),
    )
    .await?;
    let config = "site_name: Orchard\nnav:\n  - Fruit: index.md#fruit\n  - \
                  Mail: mailto:team@example.org\n";
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        (config).as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("superseded")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(
        html.contains("href=\"./#fruit\"") || html.contains("href=\"#fruit\"")
    );
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yaml"),
        (config).as_ref(),
    )
    .await?;
    let error = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await
    .err()
    .expect("ambiguous config must fail");
    assert!(
        error
            .to_string()
            .contains("both mkdocs.yml and mkdocs.yaml")
    );
    Ok(())
}

#[tokio::test]
async fn mkdocs_reads_native_dot_pages_hints_without_python() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::create_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        ("site_name: Ordered\nplugins: [awesome-pages, search]\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        ("# Home\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/guide.md"),
        ("# Guide\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/.pages"),
        ("nav:\n  - Start here: index.md\n  - Read next: guide.md\n").as_ref(),
    )
    .await?;
    let (dataset, plan) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    let PublishOutcome::Published(publication) = Publisher::new(dataset)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plan, output.path())
        .await?
    else {
        panic!("superseded")
    };
    let html =
        tokio::fs::read_to_string(publication.directory.join("index.html"))
            .await?;
    assert!(html.contains("Start here"));
    assert!(html.contains("Read next"));
    async_fs_io::write_bytes(
        source.path().join("docs/.pages"),
        ("sort: natural\n").as_ref(),
    )
    .await?;
    // Such a file is left out and reported; the pages keep their own order.
    let (dataset, _) = BuildRequest {
        source:  source.path().to_owned(),
        output:  Some(output.path().to_owned()),
        options: grapharch::app::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    let archive = output.path().join("graph.nq");
    dataset.export(archive.clone()).await?;
    let graph = tokio::fs::read_to_string(archive).await?;
    assert!(
        graph.lines().any(|line| {
            line.contains("This source is left out: navigation hints")
        }),
        "unsupported .pages options must not disappear silently"
    );
    Ok(())
}
