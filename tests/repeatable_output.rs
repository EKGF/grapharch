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

/// The files that a build of `fixture` in `folder` writes, by path.
fn built(fixture: &str, folder: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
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
            } else {
                files.insert(
                    path.strip_prefix(&output)?.display().to_string(),
                    std::fs::read(&path)?,
                );
            }
        }
    }
    Ok(files)
}

/// The content of the file at `path` without the random names of publishing
/// jobs. Those names take part in the order of the graph's statements.
fn without_jobs(path: &str, bytes: &[u8]) -> String {
    let uuid = regex::Regex::new(
        "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[0-9a-f]{4}-[0-9a-f]{12}",
    )
    .expect("the pattern is valid");
    let text = String::from_utf8_lossy(bytes);
    let text = uuid.replace_all(&text, "JOB");
    if !path.ends_with(".nq") {
        return text.into_owned();
    }
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    lines.join("\n")
}

#[test]
fn two_builds_publish_the_same_files() -> Result<()> {
    for fixture in ["specs-single", "specs-versions"] {
        let root = tempfile::tempdir()?;
        let first = built(fixture, &root.path().join("a"))?;
        std::thread::sleep(Duration::from_millis(1100));
        let second = built(fixture, &root.path().join("a-longer-name"))?;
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
            .filter(|(path, bytes)| {
                second[*path] != **bytes &&
                    without_jobs(path, bytes) !=
                        without_jobs(path, &second[*path])
            })
            .map(|(path, _)| path)
            .collect();
        assert!(different.is_empty(), "{fixture}: {different:?}");
    }
    Ok(())
}
