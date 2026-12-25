use {anyhow::Result, std::path::Path};

async fn build(root: &Path) -> Result<std::process::Output> {
    Ok(
        tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(root)
            .arg("--output")
            .arg(root.join("output"))
            .output()
            .await?,
    )
}

#[tokio::test]
async fn docusaurus_project_publishes_docs_without_evaluating_config()
-> Result<()> {
    for config in [
        "docusaurus.config.js",
        "docusaurus.config.ts",
        "docusaurus.config.mts",
        "docusaurus.config.cts",
        "docusaurus.config.mjs",
        "docusaurus.config.cjs",
    ] {
        let root = tempfile::tempdir()?;
        async_fs_io::ensure_dir(root.path().join("docs")).await?;
        for (path, text) in [
            (
                config,
                "throw new Error('configuration must never execute');",
            ),
            (
                "docs/guide.md",
                "# The guide\n\nPublished content.",
            ),
            (
                "blog/draft.md",
                "# Private draft\n\nOutside the docs tree.",
            ),
        ] {
            let path = root.path().join(path);
            async_fs_io::ensure_dir(path.parent().unwrap()).await?;
            async_fs_io::write_bytes(path, text.as_bytes()).await?;
        }
        let result = build(root.path()).await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let data = tokio::fs::read_to_string(
            root.path().join("output/documentation.nq"),
        )
        .await?;
        assert!(data.contains("Published content."));
        assert!(!data.contains("Outside the docs tree."));
    }
    Ok(())
}

#[tokio::test]
async fn docusaurus_publishes_mdx() -> Result<()> {
    let root = tempfile::tempdir()?;
    async_fs_io::ensure_dir(root.path().join("docs")).await?;
    for (path, text) in [
        ("docusaurus.config.js", "export default {};"),
        (
            "docs/guide.mdx",
            "import Widget from './Widget';\n\n# Guide\n\n<Widget \
             title=\"Tides\">Twice a day.</Widget>\n",
        ),
    ] {
        async_fs_io::write_bytes(root.path().join(path), text.as_bytes())
            .await?;
    }
    let result = build(root.path()).await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let page = tokio::fs::read_to_string(
        root.path().join("output/site/docs/guide/index.html"),
    )
    .await?;
    assert!(page.contains("<strong>Tides</strong>"));
    assert!(page.contains("Twice a day."));
    assert!(!page.contains("./Widget"));
    Ok(())
}
