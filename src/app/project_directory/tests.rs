use {super::*, std::fs};

/// The names in the `.grapharch/` directory of `source`, after preparing it.
async fn prepared(source: &Path) -> Result<Vec<String>> {
    let source = source.canonicalize()?;
    let project = ProjectDirectory::of(&source).await?;
    project.prepare().await?;
    let mut names: Vec<String> = fs::read_dir(&project.path)?
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    Ok(names)
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[tokio::test]
async fn a_deleted_configuration_does_not_come_back() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "README.md", "# Harbour\n");
    assert_eq!(prepared(root.path()).await?, [
        ".gitignore",
        "grapharch.ttl"
    ]);
    fs::remove_file(root.path().join(".grapharch/grapharch.ttl"))?;
    assert_eq!(prepared(root.path()).await?, [".gitignore"]);
    Ok(())
}

#[tokio::test]
async fn a_site_of_another_tool_gets_a_configuration_too() -> Result<()> {
    for (path, text) in [
        ("mkdocs.yml", "site_name: Harbour\n"),
        ("book.toml", "[book]\ntitle = \"Harbour\"\n"),
        ("docusaurus.config.js", ""),
    ] {
        let root = tempfile::tempdir()?;
        write(root.path(), path, text);
        assert_eq!(
            prepared(root.path()).await?,
            [".gitignore", "grapharch.ttl"],
            "{path}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_configured_repository_gets_no_configuration() -> Result<()> {
    const PROJECT: &str =
        "<urn:example:project> a \
         <https://ekgf.org/ontology/grapharch#Project> .\n";
    for (path, text) in [
        ("grapharch.ttl", PROJECT),
        ("publication/site.ttl", PROJECT),
        ("docs/.grapharch/project.ttl", PROJECT),
    ] {
        let root = tempfile::tempdir()?;
        write(root.path(), path, text);
        write(root.path(), "README.md", "# Harbour\n");
        assert_eq!(
            prepared(root.path()).await?,
            [".gitignore"],
            "{path}"
        );
    }
    // The repository around the source counts too.
    let root = tempfile::tempdir()?;
    fs::create_dir(root.path().join(".git"))?;
    write(root.path(), "publication/site.ttl", PROJECT);
    write(root.path(), "docs/README.md", "# Harbour\n");
    assert_eq!(prepared(&root.path().join("docs")).await?, [
        ".gitignore"
    ]);
    Ok(())
}

#[tokio::test]
async fn a_source_file_uses_its_directory() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "harbour.ttl", "");
    let file = root.path().join("harbour.ttl").canonicalize()?;
    let project = ProjectDirectory::of(&file).await?;
    project.prepare().await?;
    let directory = root.path().canonicalize()?;
    assert_eq!(
        project.output(),
        directory.join(".grapharch/output")
    );
    assert!(!directory.join(".grapharch/grapharch.ttl").exists());
    Ok(())
}

#[tokio::test]
async fn an_ignore_file_keeps_its_lines() -> Result<()> {
    for (before, after) in [
        ("", "/output/\n"),
        ("/cache/", "/cache/\n/output/\n"),
        ("/cache/\r\n", "/cache/\r\n/output/\n"),
        ("# ours\n/output/\r\n", "# ours\n/output/\r\n"),
        ("output\n", "output\n"),
    ] {
        let root = tempfile::tempdir()?;
        write(root.path(), ".grapharch/.gitignore", before);
        for _ in 0..2 {
            prepared(root.path()).await?;
            assert_eq!(
                fs::read_to_string(root.path().join(".grapharch/.gitignore"))?,
                after
            );
        }
    }
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn a_read_only_source_asks_for_another_output() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir()?;
    write(root.path(), "README.md", "# Harbour\n");
    fs::set_permissions(root.path(), PermissionsExt::from_mode(0o500))?;
    let result = prepared(root.path()).await;
    fs::set_permissions(root.path(), PermissionsExt::from_mode(0o700))?;
    // The superuser may write everywhere.
    if let Err(error) = result {
        assert!(
            format!("{error:#}").contains("--output"),
            "{error:#}"
        );
    }
    Ok(())
}
