//! One source file that cannot be read never costs the rest of the website:
//! it is a quality issue that names the file, and only `--strict` and
//! `--fail-fast` make it fail the build.
use {
    anyhow::Result,
    std::{
        path::{Path, PathBuf},
        process::Output,
    },
    tokio::process::Command,
};

fn write(root: &Path, path: &str, body: impl AsRef<[u8]>) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

struct Project {
    directory: tempfile::TempDir,
}

impl Project {
    /// A readable page beside files that no collector can read.
    fn with_unreadable_files() -> Result<Self> {
        let project = Self { directory: tempfile::tempdir()? };
        let root = project.source();
        write(&root, "README.md", "# Harbour\n\nThe quay.\n");
        write(&root, "guide.md", "# Guide\n\nMoor here.\n");
        write(&root, "openapi.json", "{\"openapi\": ");
        write(&root, "tides.parquet", "not parquet");
        write(&root, "schema.graphql", [0xff, 0xfe, 0x00]);
        write(&root, "chart.pdf", "not a PDF");
        write(&root, "buoy.png", "not an image");
        Ok(project)
    }

    fn source(&self) -> PathBuf { self.directory.path().join("source") }

    fn site(&self) -> PathBuf { self.directory.path().join("output/site") }

    async fn build(&self, flag: Option<&str>) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .args(flag)
            .arg(self.source())
            .arg("--output")
            .arg(self.directory.path().join("output"))
            .output()
            .await?)
    }
}

#[tokio::test]
async fn unreadable_files_are_reported_and_the_rest_is_published() -> Result<()>
{
    let project = Project::with_unreadable_files()?;
    let output = project.build(None).await?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let page = |path: &str| {
        std::fs::read_to_string(project.site().join(path)).unwrap()
    };
    assert!(page("guide/index.html").contains("Moor here."));
    let report = page("quality-issues.html");
    for file in [
        "openapi.json",
        "tides.parquet",
        "schema.graphql",
        "chart.pdf",
        "buoy.png",
    ] {
        assert!(report.contains(file), "{file} is not reported");
    }
    assert!(report.contains("collection-failed"));
    // A published page does not tell where it was built.
    let source = std::fs::canonicalize(project.source())?;
    assert!(
        !report.contains(&*source.to_string_lossy()),
        "{report}"
    );
    Ok(())
}

#[tokio::test]
async fn strict_and_fail_fast_builds_fail_on_an_unreadable_file() -> Result<()>
{
    let project = Project::with_unreadable_files()?;
    let output = project.build(Some("--strict")).await?;
    assert!(!output.status.success());
    assert!(project.site().join("guide/index.html").is_file());

    let project = Project::with_unreadable_files()?;
    let output = project.build(Some("--fail-fast")).await?;
    assert!(!output.status.success());
    assert!(!project.site().join("index.html").exists());
    Ok(())
}
