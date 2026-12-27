//! The same sources, built by the same GraphArch, make the same pages: in any
//! directory, and however the remote of the checkout is written. Only the
//! exported graph and the manifests keep a record of the run.
use {
    anyhow::{Result, ensure},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

/// The files that hold a record of the run.
const RUN: [&str; 2] = [".nq", "manifest.yaml"];
const TOKEN: &str = "SECRETTOKEN";

struct Checkout(PathBuf);

impl Checkout {
    /// One commit, the same in every directory.
    async fn create(directory: PathBuf, remote: Option<&str>) -> Result<Self> {
        for (path, text) in [
            (
                "README.md",
                "# Harbour\n\nSee the [guide](guide.md).\n",
            ),
            ("guide.md", "# Guide\n\nTie up here.\n"),
            (
                "berth.ttl",
                "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
                 @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
                 <urn:example:Berth> a owl:Class ; rdfs:label \"Berth\" .\n",
            ),
        ] {
            std::fs::create_dir_all(&directory)?;
            std::fs::write(directory.join(path), text)?;
        }
        let checkout = Self(directory);
        checkout
            .git(&["init", "-q", "--initial-branch=main"])
            .await?;
        checkout.git(&["add", "."]).await?;
        checkout.git(&["commit", "-q", "-m", "one"]).await?;
        if let Some(remote) = remote {
            checkout.git(&["remote", "add", "origin", remote]).await?;
        }
        Ok(checkout)
    }

    async fn git(&self, arguments: &[&str]) -> Result<()> {
        let output = Command::new("git")
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "core.autocrlf=false"])
            .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
            .args(arguments)
            .env("GIT_AUTHOR_DATE", "2026-01-02T03:04:05Z")
            .env("GIT_COMMITTER_DATE", "2026-01-02T03:04:05Z")
            .current_dir(&self.0)
            .output()
            .await?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    /// Everything a build writes, by its path below the output directory.
    async fn build(&self) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
        let output = tempfile::tempdir()?;
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--output"])
            .arg(output.path())
            .current_dir(&self.0)
            .output()
            .await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut files = BTreeMap::new();
        let mut directories = vec![output.path().to_owned()];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(directory)? {
                let path = entry?.path();
                if path.is_dir() {
                    directories.push(path);
                } else {
                    files.insert(
                        path.strip_prefix(output.path())?.to_owned(),
                        std::fs::read(&path)?,
                    );
                }
            }
        }
        Ok(files)
    }
}

fn is_page(path: &Path) -> bool {
    path.starts_with("site") &&
        !RUN.iter().any(|end| path.to_string_lossy().ends_with(end))
}

fn assert_same_pages(
    one: &BTreeMap<PathBuf, Vec<u8>>,
    other: &BTreeMap<PathBuf, Vec<u8>>,
    what: &str,
) {
    assert!(one.keys().eq(other.keys()), "{what}");
    let changed: Vec<_> = one
        .iter()
        .filter(|(path, content)| is_page(path) && other[*path] != **content)
        .map(|(path, _)| path.display().to_string())
        .collect();
    assert!(changed.is_empty(), "{what}: {changed:#?}");
}

/// The statements of the graph, without the random names of the run and the
/// names of the stored graphs, which are made from them.
fn statements(files: &BTreeMap<PathBuf, Vec<u8>>) -> Result<BTreeSet<String>> {
    let text =
        std::str::from_utf8(&files[Path::new("documentation.nq")])?.to_owned();
    let run = regex::Regex::new(
        "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}|urn:grapharch:graph:\
         [0-9a-f]{64}",
    )?;
    Ok(text
        .lines()
        .map(|line| run.replace_all(line, "RUN").into_owned())
        .collect())
}

fn project(files: &BTreeMap<PathBuf, Vec<u8>>) -> Result<String> {
    let manifest =
        std::str::from_utf8(&files[Path::new("site/manifest.yaml")])?;
    Ok(manifest
        .lines()
        .find_map(|line| line.strip_prefix("project: "))
        .unwrap_or_default()
        .to_owned())
}

#[tokio::test]
async fn checkouts_of_one_repository_make_the_same_pages() -> Result<()> {
    let root = tempfile::tempdir()?;
    let at = |name: &str| root.path().join(name);
    let first = Checkout::create(
        at("harbour"),
        Some("https://github.com/example/harbour"),
    )
    .await?;
    let built = first.build().await?;
    assert_eq!(
        project(&built)?,
        "urn:grapharch:project:example/harbour"
    );
    assert_same_pages(&built, &first.build().await?, "a second build");

    // Another directory, and every other way to write the remote.
    for (directory, remote) in [
        ("elsewhere", "https://github.com/example/harbour"),
        ("suffix", "https://github.com/example/harbour.git"),
        ("ssh", "git@github.com:example/harbour.git"),
        (
            "token",
            "https://x-access-token:SECRETTOKEN@github.com/example/harbour",
        ),
    ] {
        let other = Checkout::create(at(directory), Some(remote)).await?;
        let other = other.build().await?;
        assert_same_pages(&built, &other, directory);
        let (one, other) = (statements(&built)?, statements(&other)?);
        let changed: Vec<_> = one.symmetric_difference(&other).collect();
        assert!(changed.is_empty(), "{directory}: {changed:#?}");
    }
    Ok(())
}

#[tokio::test]
async fn a_token_in_a_remote_is_never_published() -> Result<()> {
    let root = tempfile::tempdir()?;
    for (index, remote) in [
        "https://SECRETTOKEN@git.example.org/o/harbour.git",
        "https://git.example.org/o/harbour.git?private_token=SECRETTOKEN",
    ]
    .into_iter()
    .enumerate()
    {
        let checkout =
            Checkout::create(root.path().join(index.to_string()), Some(remote))
                .await?;
        let built = checkout.build().await?;
        assert_eq!(
            project(&built)?,
            "urn:grapharch:project:o/harbour"
        );
        for (path, content) in &built {
            assert!(
                !content
                    .windows(TOKEN.len())
                    .any(|window| window == TOKEN.as_bytes()),
                "{} has the token",
                path.display()
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_repository_without_a_remote_is_the_local_project() -> Result<()> {
    let root = tempfile::tempdir()?;
    let checkout = Checkout::create(root.path().join("harbour"), None).await?;
    assert_eq!(
        project(&checkout.build().await?)?,
        "urn:grapharch:project:local"
    );
    Ok(())
}

/// The path of every file in the graph, by its identifier.
fn placed(
    files: &BTreeMap<PathBuf, Vec<u8>>,
) -> Result<BTreeMap<String, String>> {
    let path = regex::Regex::new(
        "(?m)^<(urn:grapharch:file:[^>]+)> <[^>]+#filePath> \"([^\"]+)\"",
    )?;
    let text = std::str::from_utf8(&files[Path::new("documentation.nq")])?;
    Ok(path
        .captures_iter(text)
        .map(|found| (found[1].to_owned(), found[2].to_owned()))
        .collect())
}

#[tokio::test]
async fn a_file_has_one_identifier_in_every_build_of_its_repository()
-> Result<()> {
    let root = tempfile::tempdir()?;
    let remote = Some("https://git.example.org/o/harbour.git");
    let checkout = Checkout::create(root.path().join("one"), remote).await?;
    std::fs::create_dir(checkout.0.join("data"))?;
    std::fs::write(
        checkout.0.join("data/fees.csv"),
        "berth,fee\n1,2\n",
    )?;
    std::fs::copy(
        checkout.0.join("berth.ttl"),
        checkout.0.join("data/quay.ttl"),
    )?;
    let whole = placed(&checkout.build().await?)?;
    let paths: BTreeSet<_> = whole.values().map(String::as_str).collect();
    assert_eq!(
        paths,
        BTreeSet::from([
            "README.md",
            "berth.ttl",
            "data/fees.csv",
            "data/quay.ttl",
            "guide.md",
        ])
    );
    assert_eq!(whole.len(), paths.len());
    // A build of one directory describes the same files, not other ones.
    let part = placed(&Checkout(checkout.0.join("data")).build().await?)?;
    assert_eq!(part.len(), 2, "{part:?}");
    for (file, path) in part {
        assert_eq!(whole.get(&file), Some(&path));
    }
    Ok(())
}
