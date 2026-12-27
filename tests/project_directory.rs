//! `.grapharch/`: what a build creates there, and that this changes nothing
//! in what it builds.
use {
    anyhow::{Context, Result},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        process::Output,
    },
    tokio::process::Command,
};

/// The endings of the files that hold random identifiers.
const RANDOM: [&str; 3] = [".nq", "manifest.yaml", "request.yaml"];
/// The beginning of a line of an example.
const EXAMPLE: &str = "#<";

fn sources() -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    for (path, text) in [
        (
            "README.md",
            "# Harbour\n\nSee the [guide](guide.md).\n",
        ),
        ("guide.md", "# Guide\n\nTie up here.\n"),
        ("drafts/plan.md", "# Plan\n\nA new quay.\n"),
        ("NOTES.md", "# Notes\n\nDredge.\n"),
        (
            "berth.ttl",
            "@prefix owl: <http://www.w3.org/2002/07/owl#> \
             .\n<urn:example:Berth> a owl:Class .\n",
        ),
    ] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, text)?;
    }
    Ok(root)
}

async fn build(root: &Path, options: &[&str]) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .args(options)
        .current_dir(root)
        .output()
        .await?)
}

fn passed(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).replace('\\', "/")
}

fn files(site: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut directories = vec![site.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
            } else if !RANDOM
                .iter()
                .any(|end| path.to_string_lossy().ends_with(end))
            {
                files.insert(
                    path.strip_prefix(site)?.to_owned(),
                    std::fs::read(&path)?,
                );
            }
        }
    }
    Ok(files)
}

#[tokio::test]
async fn the_new_configuration_changes_nothing_until_it_is_used() -> Result<()>
{
    let root = sources()?;
    let root = root.path();
    let said = passed(&build(root, &["--strict"]).await?);
    assert!(
        said.contains("\nOutput: .grapharch/output\n") &&
            said.contains("\nOpen .grapharch/output/site/index.html\n"),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".grapharch/.gitignore"))?,
        "/output/\n"
    );
    let site = root.join(".grapharch/output/site");
    let with = files(&site)?;
    let configuration = root.join(".grapharch/grapharch.ttl");
    let starter = std::fs::read_to_string(&configuration)?;
    std::fs::remove_file(&configuration)?;
    passed(&build(root, &["--strict"]).await?);
    assert!(!configuration.exists());
    let without = files(&site)?;
    assert!(with.keys().eq(without.keys()));
    for (path, content) in &with {
        assert!(
            without[path] == *content,
            "{} differs",
            path.display()
        );
    }

    // Every example works, alone and with the others.
    let examples: Vec<&str> = starter
        .lines()
        .filter(|line| line.starts_with(EXAMPLE))
        .collect();
    assert!(examples.len() >= 4, "{starter}");
    for used in examples
        .iter()
        .map(|example| vec![*example])
        .chain([examples.clone()])
    {
        let mut text = starter.clone();
        for example in &used {
            text = text.replace(example, &example[1..]);
        }
        std::fs::write(&configuration, text)?;
        passed(&build(root, &["--strict"]).await?);
        let home = std::fs::read_to_string(site.join("index.html"))?;
        let plan = site.join("drafts/plan/index.html").exists();
        let uses = |term: &str| used.iter().any(|line| line.contains(term));
        assert_eq!(home.contains("My project"), uses("dct:title"));
        assert_eq!(plan, !uses("excludeSourcePath"), "{used:?}");
        assert_eq!(
            home.contains("https://example.org/my-project/"),
            uses("publicationUrl"),
            "{used:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_explicit_output_leaves_the_sources_as_they_are() -> Result<()> {
    let root = sources()?;
    let output = tempfile::tempdir()?;
    let output = output.path().join("published");
    let before = files(root.path())?;
    let option = output.to_str().context("UTF-8")?;
    passed(&build(root.path(), &["--output", option]).await?);
    assert!(output.join("site/index.html").is_file());
    assert_eq!(files(root.path())?, before);
    assert!(!output.join(".preview").exists());
    assert!(!output.join(".grapharchignore").exists());
    Ok(())
}
