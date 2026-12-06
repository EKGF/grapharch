//! The four public EKGF Material for MkDocs configurations import unchanged:
//! Python YAML tags are read as data, plugins map to GraphArch features or
//! warnings, and nothing named by the configuration is executed.
use {
    anyhow::Result,
    grapharch::publication::quick_build::BuildRequest,
    std::path::Path,
};

async fn collects(configuration: &str) -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    let root = source.path();
    async_fs_io::write_bytes(root.join("mkdocs.yml"), (configuration).as_ref())
        .await?;
    for directory in ["docs", "docs/diagrams/src", "docs/stylesheets"] {
        async_fs_io::ensure_dir(root.join(directory)).await?;
    }
    async_fs_io::write_bytes(
        root.join("docs/index.md"),
        ("# Home\n\nAn EKG.\n").as_ref(),
    )
    .await?;
    async_fs_io::write_bytes(
        root.join("abbreviations.md"),
        ("*[EKG]: Knowledge\n").as_ref(),
    )
    .await?;
    // A hook named by the configuration must never run.
    async_fs_io::write_bytes(
        root.join("docs/main.py"),
        ("open('executed', 'w').close()\n").as_ref(),
    )
    .await?;
    BuildRequest {
        source:  root.to_owned(),
        output:  output.path().to_owned(),
        options: grapharch::publication::quick_build::BuildOptions::offline(),
    }
    .collect()
    .await?;
    assert!(!Path::new(&root.join("executed")).exists());
    Ok(())
}

#[tokio::test]
async fn ekg_principles_configuration_imports_unchanged() -> Result<()> {
    collects(include_str!(
        "fixtures/mkdocs-material/ekg-principles.yml"
    ))
    .await
}

#[tokio::test]
async fn ekg_method_configuration_imports_unchanged() -> Result<()> {
    collects(include_str!(
        "fixtures/mkdocs-material/ekg-method.yml"
    ))
    .await
}

#[tokio::test]
async fn ekg_maturity_configuration_imports_unchanged() -> Result<()> {
    collects(include_str!(
        "fixtures/mkdocs-material/ekg-maturity.yml"
    ))
    .await
}

#[tokio::test]
async fn ekg_catalog_configuration_imports_unchanged() -> Result<()> {
    collects(include_str!(
        "fixtures/mkdocs-material/ekg-catalog.yml"
    ))
    .await
}

#[tokio::test]
async fn unknown_python_tag_is_a_diagnostic_not_a_failure() -> Result<()> {
    collects(
        "site_name: Knowledge\nmarkdown_extensions:\n  - pymdownx.emoji:\n      \
         emoji_index: !!python/name:os.system\n",
    )
    .await
}

#[tokio::test]
async fn hooks_and_unknown_plugins_are_reported_but_never_run() -> Result<()> {
    collects(
        "site_name: Knowledge\nhooks: [docs/main.py]\nplugins:\n  - \
         mkdocstrings\n  - search:\n      lang: [ja]\n",
    )
    .await
}

#[tokio::test]
async fn material_markup_does_not_create_unresolved_links() -> Result<()> {
    let source = tempfile::tempdir()?;
    let output = tempfile::tempdir()?;
    async_fs_io::ensure_dir(source.path().join("docs")).await?;
    async_fs_io::write_bytes(
        source.path().join("mkdocs.yml"),
        b"site_name: EKGF\ntheme: material\nplugins: [material-ekgf]\n",
    )
    .await?;
    async_fs_io::write_bytes(
        source.path().join("docs/index.md"),
        br#"# Home

<span id="ontology"></span>

[Jump to ontology](#ontology)

<span class="objective-badge" data-letter="A"></span> Objective

:octicons-arrow-right-24: Continue.
"#,
    )
    .await?;
    let result = tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--strict", "--output"])
        .arg(output.path())
        .arg(source.path())
        .output()
        .await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let html = tokio::fs::read_to_string(output.path().join("site/index.html"))
        .await?;
    assert!(html.contains("href=\"#ontology\""));
    assert!(html.contains("class=\"identifier-badge\">A</span>"));
    let document = scraper::Html::parse_document(&html);
    let icon =
        scraper::Selector::parse("article svg[aria-hidden='true']").unwrap();
    assert!(document.select(&icon).next().is_some());
    Ok(())
}
