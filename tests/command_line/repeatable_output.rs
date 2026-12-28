//! Two builds of the same source publish the same files.
//!
//! The builds run in folders with names of different lengths and more than
//! a second apart, so a path or the time in an output, such as the date of
//! a PDF, is found too.
use {
    anyhow::{Result, ensure},
    std::{
        collections::BTreeMap,
        path::Path,
        process::Command,
        time::Duration,
    },
};

/// Copy the files of `from` into `to`.
fn copy(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn run(program: &str, folder: &Path, arguments: &[&str]) -> Result<()> {
    let output = Command::new(program)
        .args(arguments)
        .current_dir(folder)
        // A commit has the same name in both folders.
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()?;
    ensure!(
        output.status.success(),
        "{program} {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// The files that a build of `fixture` in `folder` publishes, by path. The
/// request of a build, which is hidden, has the random name of its job.
fn built(
    fixture: &str,
    folder: &Path,
    uncommitted: Option<&str>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let source = folder.join("source");
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chapters");
    copy(&fixtures.join(fixture), &source)?;
    for arguments in [
        &["init", "-q", "-b", "main"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "release",
        ],
        &["tag", "v1"],
    ] {
        run("git", &source, arguments)?;
    }
    if let Some(text) = uncommitted {
        std::fs::write(source.join("README.md"), text)?;
    }
    run(env!("CARGO_BIN_EXE_grapharch"), &source, &[
        "build",
        "--offline",
        "--output",
        "../output",
    ])?;
    let output = folder.join("output");
    let mut files = BTreeMap::new();
    let mut folders = vec![output.clone()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(next)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            {
                files.insert(
                    path.strip_prefix(&output)?.display().to_string(),
                    std::fs::read(&path)?,
                );
            }
        }
    }
    Ok(files)
}

#[test]
fn two_builds_publish_the_same_files() -> Result<()> {
    for fixture in ["specs-single", "specs-versions"] {
        let root = tempfile::tempdir()?;
        let first = built(fixture, &root.path().join("a"), None)?;
        std::thread::sleep(Duration::from_millis(1100));
        let second = built(fixture, &root.path().join("a-longer-name"), None)?;
        assert_eq!(
            first.keys().collect::<Vec<_>>(),
            second.keys().collect::<Vec<_>>()
        );
        assert!(
            first.contains_key("documentation.nq"),
            "{:?}",
            first.keys()
        );
        let different: Vec<&String> = first
            .iter()
            .filter(|(path, bytes)| second[*path] != **bytes)
            .map(|(path, _)| path)
            .collect();
        assert!(different.is_empty(), "{fixture}: {different:?}");
    }
    Ok(())
}

/// The name of the publishing job in a manifest.
fn job(files: &BTreeMap<String, Vec<u8>>) -> Result<String> {
    let manifest = String::from_utf8_lossy(&files["site/manifest.yaml"]);
    manifest
        .lines()
        .find_map(|line| line.strip_prefix("job: "))
        .map(str::to_owned)
        .ok_or_else(|| anyhow::anyhow!("no job: {manifest}"))
}

#[test]
fn a_change_that_is_not_committed_gives_the_job_another_name() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut names = Vec::new(); // bounded: three builds.
    for (folder, text) in [("a", "# One"), ("b", "# One"), ("c", "# Two")] {
        names.push(job(&built(
            "specs-single",
            &root.path().join(folder),
            Some(text),
        )?)?);
    }
    assert_eq!(names[0], names[1]);
    assert_ne!(names[0], names[2]);
    Ok(())
}
