//! A build into the output of an earlier version replaces it: the project of
//! the same sources had another name before 0.3.38. The output of another
//! project, and files that no build wrote, are kept.
use {
    anyhow::{Result, ensure},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const REMOTE: &str = "https://github.com/example/harbour.git";
/// Named by version 0.3.36, for the root of a checkout: its remote or the
/// name of its directory, the project and the target.
const EARLIER: [(&str, &str, &str); 3] = [
    (
        REMOTE,
        "3f8e867a1689954d626f2e62d43718914a9dc78ab83d14e956af16ee44384457",
        "9c1d3ec4d7b2394fc911f670e0ca163599437fe8facf42c5e28057a7522fb58c",
    ),
    (
        "git@github.com:example/harbour.git",
        "434123ad7b8be1213a9eb8fee34db67e3c1b2dba52e61ab31965c07bd8a2319d",
        "40b09f9c98449de7a78c9e3f205e57511bf549ff9ab931db6b0954a3cdb91dd1",
    ),
    (
        "local",
        "1c0d0f64413b084b11ebb690e906a58a6bb211742d0b271de1a34eb87663671f",
        "3ee7be1da07f7c7283aa6cfe8359c5413cc1c3edd60d1d73a584b9874a2e9ec5",
    ),
];

struct Checkout {
    _root:  tempfile::TempDir,
    path:   PathBuf,
    output: PathBuf,
}

impl Checkout {
    /// The checkout `remote`, or without a remote the directory `remote`.
    async fn of(remote: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let url = remote.contains(':');
        let path = root.path().join(if url { "checkout" } else { remote });
        std::fs::create_dir(&path)?;
        std::fs::write(path.join("README.md"), "# Harbour\n\nHello.\n")?;
        let checkout = Self {
            output: root.path().join("output"),
            path,
            _root: root,
        };
        checkout.git(&["init", "-q"]).await?;
        checkout.git(&["add", "."]).await?;
        checkout.git(&["commit", "-q", "-m", "one"]).await?;
        if url {
            checkout.git(&["remote", "add", "origin", remote]).await?;
        }
        Ok(checkout)
    }

    async fn git(&self, arguments: &[&str]) -> Result<()> {
        let status = Command::new("git")
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
            .args(arguments)
            .current_dir(&self.path)
            .status()
            .await?;
        ensure!(status.success(), "git {arguments:?}");
        Ok(())
    }

    /// Build into `output`, or into the default directory.
    async fn build(&self, output: Option<&Path>) -> Result<()> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_grapharch"));
        command.args(["build", "--offline"]);
        if let Some(output) = output {
            command.arg("--output").arg(output);
        }
        let result = command.arg(&self.path).output().await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    }

    fn default_output(&self) -> PathBuf { self.path.join(".grapharch/output") }
}

/// Turn the output in `output` into one of version 0.3.36, with a page that
/// is no longer produced.
fn made_by_0_3_36(output: &Path, project: &str, target: &str) -> Result<()> {
    std::fs::write(output.join("site/old.html"), "old")?;
    for file in ["site/manifest.yaml", ".grapharch-site.request.yaml"] {
        let path = output.join(file);
        let mut lines = Vec::new();
        for line in std::fs::read_to_string(&path)?.lines() {
            lines.push(match line.split_once(": ") {
                Some(("project", _)) => {
                    format!("project: urn:grapharch:quick-project:{project}")
                },
                Some(("target", _)) => {
                    format!("target: urn:grapharch:quick-target:{target}")
                },
                Some(("source", _)) if file.contains("request") => continue,
                _ => line.to_owned(),
            });
            if line == "files:" {
                lines.push("- old.html".to_owned());
            }
        }
        std::fs::write(path, lines.join("\n") + "\n")?;
    }
    Ok(())
}

fn assert_replaced(output: &Path) -> Result<()> {
    assert!(!output.join("site/old.html").exists());
    assert!(output.join("site/index.html").is_file());
    let manifest = std::fs::read_to_string(output.join("site/manifest.yaml"))?;
    assert!(
        manifest.contains("project: urn:grapharch:project:"),
        "{manifest}"
    );
    Ok(())
}

#[tokio::test]
async fn an_output_of_an_earlier_version_is_replaced() -> Result<()> {
    for (remote, project, target) in EARLIER {
        let checkout = Checkout::of(remote).await?;
        for chosen in [Some(checkout.output.as_path()), None] {
            let output =
                chosen.map_or(checkout.default_output(), Path::to_owned);
            checkout.build(chosen).await?;
            made_by_0_3_36(&output, project, target)?;
            checkout.build(chosen).await?;
            assert_replaced(&output)?;
            // And the output that replaced it.
            checkout.build(chosen).await?;
            assert_replaced(&output)?;
        }
    }
    Ok(())
}

/// A cache can hold the site alone.
#[tokio::test]
async fn a_restored_site_without_its_request_is_replaced() -> Result<()> {
    let (_, project, target) = EARLIER[1];
    let checkout = Checkout::of(REMOTE).await?;
    checkout.build(Some(&checkout.output)).await?;
    made_by_0_3_36(&checkout.output, project, target)?;
    std::fs::remove_file(checkout.output.join(".grapharch-site.request.yaml"))?;
    checkout.build(Some(&checkout.output)).await?;
    assert_replaced(&checkout.output)
}

#[tokio::test]
async fn adding_a_remote_keeps_the_output() -> Result<()> {
    let checkout = Checkout::of("harbour").await?;
    checkout.build(Some(&checkout.output)).await?;
    checkout.git(&["remote", "add", "origin", REMOTE]).await?;
    checkout.build(Some(&checkout.output)).await?;
    assert_replaced(&checkout.output)
}

#[tokio::test]
async fn a_chosen_directory_keeps_the_output_of_another_project() -> Result<()>
{
    for (one, two) in [
        (REMOTE, "https://github.com/example/other"),
        // Without a remote, both have the same project.
        ("one", "two"),
    ] {
        let (one, two) = (Checkout::of(one).await?, Checkout::of(two).await?);
        one.build(Some(&one.output)).await?;
        let site = one.output.join("site/manifest.yaml");
        let before = std::fs::read(&site)?;
        let error = two.build(Some(&one.output)).await.unwrap_err();
        assert!(
            error
                .to_string()
                .contains("another directory with --output"),
            "{error}"
        );
        assert_eq!(before, std::fs::read(&site)?);
    }
    Ok(())
}

#[tokio::test]
async fn the_default_directory_is_always_replaced_except_foreign_files()
-> Result<()> {
    let checkout = Checkout::of(REMOTE).await?;
    checkout.build(None).await?;
    let output = checkout.default_output();
    made_by_0_3_36(&output, &"0".repeat(64), &"1".repeat(64))?;
    checkout.build(None).await?;
    assert_replaced(&output)?;
    let notes = output.join("site/notes.txt");
    std::fs::write(&notes, "mine")?;
    made_by_0_3_36(&output, &"0".repeat(64), &"1".repeat(64))?;
    let error = checkout.build(None).await.unwrap_err();
    assert!(error.to_string().contains("notes.txt"), "{error}");
    assert_eq!(std::fs::read_to_string(notes)?, "mine");
    Ok(())
}
