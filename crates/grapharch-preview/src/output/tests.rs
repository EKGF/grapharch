use super::*;

/// The files of `directory`, without those that belong to no build.
fn published(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != OWN && name != IGNORE)
        .collect();
    names.sort();
    names
}

async fn build(
    output: &OutputDirectory,
    files: &[(&str, &str)],
) -> Result<PathBuf> {
    let stage = output.stage().await?;
    for (path, body) in files {
        let path = stage.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, body)?;
    }
    let home = stage.path().join("site");
    output.publish(stage, &home).await
}

#[tokio::test]
async fn a_build_replaces_every_file_of_the_last_one() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("output");
    let output = OutputDirectory::acquire(&path, Chosen::ByDefault).await?;
    assert_eq!(output.last_home().await?, None);
    let first = [("site/index.html", "first"), ("old.pdf", "old")];
    build(&output, &first).await?;
    let home = build(&output, &[("site/index.html", "second")]).await?;
    assert_eq!(published(&path), ["site"]);
    assert_eq!(
        std::fs::read_to_string(home.join("index.html"))?,
        "second"
    );
    drop(output);
    let output = OutputDirectory::acquire(&path, Chosen::ByDefault).await?;
    assert_eq!(output.last_home().await?, Some(home));
    Ok(())
}

#[tokio::test]
async fn an_interrupted_run_leaves_the_last_build_and_no_other_files()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("output");
    let output = OutputDirectory::acquire(&path, Chosen::ByDefault).await?;
    let home = build(&output, &[("site/index.html", "good")]).await?;
    let stage = output.stage().await?;
    std::fs::write(stage.path().join("half"), "written")?;
    let abandoned = stage.path().to_owned();
    drop((stage, output));
    assert!(abandoned.exists());
    let output = OutputDirectory::acquire(&path, Chosen::ByDefault).await?;
    assert!(!abandoned.exists());
    assert_eq!(output.last_home().await?, Some(home));
    Ok(())
}

#[tokio::test]
async fn a_build_without_its_end_is_not_shown_again() -> Result<()> {
    let root = tempfile::tempdir()?;
    let output =
        OutputDirectory::acquire(root.path(), Chosen::ByDefault).await?;
    build(&output, &[("site/index.html", "good")]).await?;
    output.begin().await?;
    assert_eq!(output.last_home().await?, None);
    output.complete(&output.path().join("site")).await?;
    assert_eq!(
        output.last_home().await?,
        Some(output.path().join("site"))
    );
    Ok(())
}

#[tokio::test]
async fn a_second_process_learns_where_the_first_one_serves() -> Result<()> {
    let root = tempfile::tempdir()?;
    let output =
        OutputDirectory::acquire(root.path(), Chosen::ByDefault).await?;
    let refused = |result: Result<OutputDirectory>| {
        format!(
            "{:#}",
            result.err().expect("the directory is taken")
        )
    };
    let second = OutputDirectory::acquire(root.path(), Chosen::ByDefault);
    let message = refused(second.await);
    assert!(
        message.contains("another GraphArch process") &&
            message.contains("--output"),
        "{message}"
    );
    output.announce("http://127.0.0.1:8770/").await?;
    let second = OutputDirectory::acquire(root.path(), Chosen::ByDefault);
    let message = refused(second.await);
    assert!(
        message.contains("already runs at http://127.0.0.1:8770/"),
        "{message}"
    );
    drop(output);
    OutputDirectory::acquire(root.path(), Chosen::ByDefault).await?;
    Ok(())
}

#[tokio::test]
async fn files_of_others_are_not_replaced() -> Result<()> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("thesis.md");
    std::fs::write(&file, "years of work")?;
    let message = format!(
        "{:#}",
        OutputDirectory::acquire(root.path(), Chosen::Explicitly)
            .await
            .err()
            .expect("the directory is not empty")
    );
    assert!(message.contains("--output"), "{message}");
    assert_eq!(std::fs::read_dir(root.path())?.count(), 1);
    std::fs::remove_file(file)?;
    // An earlier preview wrote here, so the next one may replace its build.
    for _ in 0..2 {
        let output =
            OutputDirectory::acquire(root.path(), Chosen::Explicitly).await?;
        build(&output, &[("site/index.html", "good")]).await?;
    }
    Ok(())
}

/// The new files are in, and one of them cannot be moved.
#[cfg(unix)]
#[tokio::test]
async fn a_build_that_cannot_be_published_leaves_the_last_one() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir()?;
    let output =
        OutputDirectory::acquire(root.path(), Chosen::ByDefault).await?;
    let home = build(&output, &[("site/index.html", "good")]).await?;
    let stage = output.stage().await?;
    std::fs::create_dir(stage.path().join("site"))?;
    // Moving a directory changes its parent entry, which needs permission.
    let locked = stage.path().to_owned();
    std::fs::set_permissions(&locked, PermissionsExt::from_mode(0o500))?;
    let result = output.publish(stage, &locked.join("site")).await;
    // The superuser may write everywhere.
    if locked.exists() {
        std::fs::set_permissions(&locked, PermissionsExt::from_mode(0o700))?;
        assert!(result.is_err());
        assert_eq!(
            std::fs::read_to_string(home.join("index.html"))?,
            "good"
        );
        assert_eq!(output.last_home().await?, Some(home));
    }
    Ok(())
}
