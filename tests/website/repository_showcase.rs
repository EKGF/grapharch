use {
    anyhow::{Result, ensure},
    grapharch::{
        app::showcases,
        registry::renderers::{PublishOutcome, Publisher},
    },
    grapharch_core::dataset::Dataset,
    std::path::Path,
};

async fn git(root: &Path, args: &[&str]) -> Result<String> {
    let result = tokio::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "git fixture: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}

/// A small code repository: a README, a guide, a license, and an agent
/// instruction file that the showcase does not select.
async fn repository(root: &Path) -> Result<String> {
    git(root, &["init", "-b", "main"]).await?;
    git(root, &["config", "user.name", "Original author"]).await?;
    git(root, &[
        "config",
        "user.email",
        "author@example.org",
    ])
    .await?;
    async_fs_io::create_dir(root.join("docs")).await?;
    async_fs_io::write_bytes(
        root.join("README.md"),
        ("# example-crate\n\nA library.\n\nSee the [guide](docs/guide.md) \
          and the [Apache license](LICENSE-APACHE).\n")
            .as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.join("docs/guide.md"),
        ("# Guide\n\nUse the [library](../README.md).\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.join("LICENSE"),
        ("Copyright original authors. Redistribution permitted.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.join("LICENSE-APACHE"),
        ("Apache License, Version 2.0.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.join("CLAUDE.md"),
        ("# Agent instructions\n\nNot documentation.\n").as_ref(),
    )
    .await?;
    git(root, &["add", "."]).await?;
    git(root, &["commit", "-m", "Code repository fixture"]).await?;
    git(root, &["rev-parse", "HEAD"]).await
}

async fn showcase(
    directory: &Path,
    url: &url::Url,
    commit: &str,
    paths: &str,
    licenses: &str,
) -> Result<std::path::PathBuf> {
    let path = directory.join("showcase.ttl");
    async_fs_io::write_bytes(
        &path,
        (format!(
            "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
             .\n<urn:grapharch:showcase:example> a ga:Showcase ; \
             ga:gitRepository \"{url}\" ; ga:gitCommit \"{commit}\" ; \
             ga:materializedPath {paths} ; ga:licensePath {licenses} .\n"
        ))
        .as_ref(),
    )
    .await?;
    Ok(path)
}

#[tokio::test]
async fn pinned_code_repository_publishes_only_selected_paths() -> Result<()> {
    let source = tempfile::tempdir()?;
    let cache = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let commit = repository(source.path()).await?;
    let url = url::Url::from_directory_path(source.path()).unwrap();
    let configuration = showcase(
        output.path(),
        &url,
        &commit,
        "\"README.md\", \"docs\", \"LICENSE\", \"LICENSE-APACHE\"",
        "\"LICENSE\", \"LICENSE-APACHE\"",
    )
    .await?;
    let (dataset, plans) =
        showcases::repository(&configuration, cache.path()).await?;
    assert_eq!(plans.len(), 1);
    let archive = output.path().join("documentation.nq");
    dataset.export(archive.clone()).await?;
    async_fs_io::remove_dir_all(source.path()).await?;
    let restored = Dataset::memory()?;
    restored.import(archive).await?;
    let site_root = output.path().join("site-root");
    let PublishOutcome::Published(site) = Publisher::new(restored)
        .with_edition(grapharch_core::pdf_name::Edition::Default)
        .render(&plans[0], &site_root)
        .await?
    else {
        panic!("expected repository publication");
    };
    let home =
        tokio::fs::read_to_string(site.directory.join("index.html")).await?;
    assert!(home.contains("example-crate"));
    assert!(home.contains("A library."));
    assert!(!home.contains("class=\"project-facts\""));
    let licensing = tokio::fs::read_to_string(
        site.directory.join("repository/licensing/index.html"),
    )
    .await?;
    assert!(licensing.contains("Redistribution permitted"));
    assert!(licensing.contains("LICENSE-APACHE"));
    assert!(
        tokio::fs::read_to_string(site.directory.join("docs/guide/index.html"))
            .await?
            .contains("Use the")
    );
    assert!(
        !site.directory.join("CLAUDE/index.html").exists(),
        "unselected repository files are never published"
    );
    assert!(
        tokio::fs::read_to_string(site.directory.join("LICENSE"))
            .await?
            .contains("Redistribution permitted")
    );
    assert!(
        tokio::fs::read_to_string(site.directory.join("LICENSE-APACHE"))
            .await?
            .contains("Apache License"),
        "every selected license is a downloadable asset"
    );
    assert!(
        tokio::fs::read_to_string(site.directory.join("provenance.html"))
            .await?
            .contains(&commit)
    );
    Ok(())
}

#[tokio::test]
async fn repository_showcase_requires_its_license_to_be_selected() -> Result<()>
{
    let source = tempfile::tempdir()?;
    let cache = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let commit = repository(source.path()).await?;
    let url = url::Url::from_directory_path(source.path()).unwrap();
    let configuration = showcase(
        output.path(),
        &url,
        &commit,
        "\"README.md\"",
        "\"LICENSE\"",
    )
    .await?;
    let error = showcases::repository(&configuration, cache.path())
        .await
        .err()
        .expect("an unselected license is rejected");
    assert!(
        error.to_string().contains("ga:licensePath"),
        "{error}"
    );
    Ok(())
}

#[tokio::test]
async fn repository_showcase_rejects_a_movable_reference() -> Result<()> {
    let source = tempfile::tempdir()?;
    let cache = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    repository(source.path()).await?;
    let url = url::Url::from_directory_path(source.path()).unwrap();
    let configuration = showcase(
        output.path(),
        &url,
        "main",
        "\"README.md\", \"LICENSE\"",
        "\"LICENSE\"",
    )
    .await?;
    let error = showcases::repository(&configuration, cache.path())
        .await
        .err()
        .expect("a branch name is not an immutable revision");
    assert!(error.to_string().contains("immutable"), "{error}");
    Ok(())
}

#[tokio::test]
async fn the_website_accepts_a_showcase_with_two_licenses() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    tokio::fs::create_dir_all(&source).await?;
    tokio::fs::write(source.join("README.md"), "# Harbour\n").await?;
    showcase(
        &source,
        &url::Url::parse("https://example.org/harbour")?,
        &"a".repeat(40),
        "\"LICENSE-MIT\", \"LICENSE-APACHE\"",
        "\"LICENSE-MIT\", \"LICENSE-APACHE\"",
    )
    .await?;
    let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose", "--output"])
        .arg(root.path().join("output"))
        .arg(&source)
        .output()
        .await?;
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{messages}");
    assert!(!messages.contains("licensePath"), "{messages}");
    Ok(())
}
