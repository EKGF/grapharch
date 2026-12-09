use anyhow::Result;

#[tokio::test]
async fn source_heading_rules_resolve_links_in_a_strict_build() -> Result<()> {
    for (config, first) in [
        (None, "gap-3--café"),
        (
            Some(("docusaurus.config.js", "export default {};")),
            "gap-3--café",
        ),
        (
            Some(("mkdocs.yml", "site_name: Anchors\n")),
            "gap-3-café",
        ),
    ] {
        let duplicate = format!("{first}-2");
        let project = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        let docs = project.path().join("docs");
        async_fs_io::ensure_dir(&docs).await?;
        if let Some((path, content)) = config {
            async_fs_io::write_bytes(
                project.path().join(path),
                content.as_bytes(),
            )
            .await?;
        }
        async_fs_io::write_bytes(
            docs.join("index.md"),
            format!("# Home\n\n[Jump](guide.md#{first})\n").as_bytes(),
        )
        .await?;
        async_fs_io::write_bytes(
            docs.join("guide.md"),
            format!(
                "# Guide\n\n[Repeat](#{duplicate})\n\n## Gap 3 — \
                 Café\n\nOne.\n\n## Gap 3 — Café-1\n\nReserved.\n\n## Gap 3 — \
                 Café\n\nTwo.\n"
            )
            .as_bytes(),
        )
        .await?;
        let result =
            tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--strict", "--offline", "--output"])
                .arg(output.path())
                .arg(project.path())
                .output()
                .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let route = if matches!(config, Some(("mkdocs.yml", _))) {
            "site/guide/index.html"
        } else {
            "site/docs/guide/index.html"
        };
        let html = tokio::fs::read_to_string(output.path().join(route)).await?;
        assert!(html.contains(&format!(r#"id="{first}""#)));
        assert!(html.contains(&format!(r#"id="{duplicate}""#)));
        assert!(html.contains("Repeat</a>"));
    }
    Ok(())
}
