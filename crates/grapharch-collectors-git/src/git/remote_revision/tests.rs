use {super::*, std::fs, tempfile::TempDir};

/// A repository with one commit, and a cache for it.
struct Fixture(TempDir);

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Result<Self> {
        let fixture = Self(tempfile::tempdir()?);
        let source = fixture.source();
        fs::create_dir(&source)?;
        fixture.git(&["init", "-b", "main"])?;
        for (path, text) in files {
            let path = source.join(path);
            fs::create_dir_all(path.parent().context("a directory")?)?;
            fs::write(path, text)?;
        }
        fixture.commit()?;
        Ok(fixture)
    }

    fn source(&self) -> PathBuf { self.0.path().join("source") }

    fn commit(&self) -> Result<String> {
        self.git(&["add", "--all"])?;
        self.git(&["commit", "-m", "A change"])?;
        self.git(&["rev-parse", "HEAD"])
    }

    fn git(&self, arguments: &[&str]) -> Result<String> {
        Self::git_in(&self.source(), arguments)
    }

    fn git_in(directory: &Path, arguments: &[&str]) -> Result<String> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(directory)
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=Example"])
            .args(["-c", "user.email=example@example.org"])
            .args(arguments)
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    async fn check_out(&self, reference: &str) -> Result<(TempDir, String)> {
        let url = url::Url::from_directory_path(self.source())
            .map_err(|()| anyhow::anyhow!("an absolute path"))?;
        let revision = RemoteRevision::fetch(
            &Network::online(),
            url.as_str(),
            reference,
            &self.0.path().join("cache"),
        )
        .await?;
        let directory = tempfile::tempdir()?;
        revision.check_out(directory.path()).await?;
        Ok((directory, revision.commit()))
    }
}

#[tokio::test]
async fn a_checkout_is_a_clean_clone_of_the_revision() -> Result<()> {
    let fixture = Fixture::new(&[
        ("README.md", "# First\n"),
        ("docs/guide.md", "# Guide\n"),
    ])?;
    let first = fixture.git(&["rev-parse", "HEAD"])?;
    fs::write(fixture.source().join("README.md"), "# Second\n")?;
    let second = fixture.commit()?;

    let (checkout, commit) = fixture.check_out("HEAD").await?;
    assert_eq!(commit, second);
    let read = |path: &str| fs::read_to_string(checkout.path().join(path));
    assert_eq!(read("README.md")?, "# Second\n");
    assert_eq!(read("docs/guide.md")?, "# Guide\n");
    // Git itself reads it: the commit, its history and an unchanged tree.
    let git = |arguments: &[&str]| Fixture::git_in(checkout.path(), arguments);
    assert_eq!(git(&["rev-parse", "HEAD"])?, second);
    assert_eq!(git(&["rev-parse", "HEAD~1"])?, first);
    assert_eq!(git(&["status", "--porcelain"])?, "");
    assert!(git(&["remote", "get-url", "origin"])?.starts_with("file://"));

    let (checkout, commit) = fixture.check_out(&first).await?;
    assert_eq!(commit, first);
    assert_eq!(
        fs::read_to_string(checkout.path().join("README.md"))?,
        "# First\n"
    );
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_out_of_the_repository_is_refused() -> Result<()> {
    let fixture = Fixture::new(&[("README.md", "# Links\n")])?;
    let link = |target: &Path, name: &str| {
        std::os::unix::fs::symlink(target, fixture.source().join(name))
    };
    link(Path::new("README.md"), "inside.md")?;
    link(Path::new("missing.md"), "nowhere.md")?;
    fixture.commit()?;
    let (checkout, _) = fixture.check_out("HEAD").await?;
    assert_eq!(
        fs::read_to_string(checkout.path().join("inside.md"))?,
        "# Links\n"
    );

    let private = fixture.0.path().join("private.txt");
    fs::write(&private, "not published\n")?;
    link(&private, "outside.txt")?;
    fixture.commit()?;
    let error = fixture.check_out("HEAD").await.unwrap_err();
    assert!(
        format!("{error:#}").contains("outside.txt leads out"),
        "{error:#}"
    );
    Ok(())
}
