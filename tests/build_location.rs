//! A publication says nothing about the machine that built it: no file of it
//! names a local directory, and the same repository built from another
//! directory gives the same publication.
use {
    anyhow::{Result, ensure},
    published_files::{LocalPaths, PublishedFiles},
    regex::bytes::{Captures, Regex},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
    tokio::process::Command,
};

#[path = "support/family_repository.rs"]
#[allow(dead_code, reason = "only its Git commands are used here")]
mod family_repository;
#[path = "support/harbour.rs"]
mod harbour;
#[path = "support/published_files.rs"]
mod published_files;

const ONTOLOGY: &str = r##"
@prefix owl:<http://www.w3.org/2002/07/owl#> .
@prefix rdfs:<http://www.w3.org/2000/01/rdf-schema#> .
@prefix dct:<http://purl.org/dc/terms/> .
@prefix h:<https://example.org/harbour#> .
<https://example.org/harbour> a owl:Ontology; dct:title "Harbour";
 dct:source <berths.csv> .
h:Quay a owl:Class; rdfs:label "Quay"; rdfs:comment "Where ships moor.";
 rdfs:isDefinedBy <https://example.org/harbour> .
h:Berth a owl:Class; rdfs:label "Berth"; rdfs:label "Mooring";
 rdfs:subClassOf h:Quay; rdfs:isDefinedBy <https://example.org/harbour> .
<#Local> a owl:Class; rdfs:label "Local" .
"##;

/// The sources of a repository without any GraphArch configuration: pages,
/// data, code, an ontology with relative IRIs, and files that cannot be read.
const REPOSITORY: &[(&str, &str)] = &[
    (
        "README.md",
        "# Harbour\n\nThe quay. See the \
         [guide](docs/guide.md).\n\n![Chart](docs/chart.svg)\n",
    ),
    (
        "docs/guide.md",
        "# Guide\n\n--8<-- \"shared.md\"\n\nThe HTML[^1].\n\n[^1]: A note.\n",
    ),
    (
        "docs/shared.md",
        "Moor here[^1].\n\n[^1]: Shared.\n",
    ),
    (
        "docs/chart.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20\" \
         height=\"20\"><rect width=\"9\" height=\"9\"/></svg>",
    ),
    ("ontology/harbour.ttl", ONTOLOGY),
    ("data/berths.csv", "name,depth\nA,3\n"),
    ("data/broken.csv", "name,depth\nA,3,4\n\"\n"),
    ("data/broken.ttl", "not Turtle <"),
    ("data/openapi.json", "{\"openapi\": "),
    (
        "data/berth.schema.json",
        r#"{"$schema":"https://json-schema.org/draft/2020-12/schema",
"title":"Berth","type":"object","properties":{"a":{"type":"string"}}}"#,
    ),
    (
        "Cargo.toml",
        "[package]\nname = \"harbour\"\nversion = \"0.1.0\"\nedition = \
         \"2024\"\n",
    ),
    (
        "src/lib.rs",
        "//! Harbour library.\n\n/// Moor a ship.\npub fn moor() {}\n",
    ),
    ("build.rs", "fn main() {}\n"),
    (
        "use-cases/use-cases.ttl",
        include_str!("../examples/use-cases/use-cases.ttl"),
    ),
];

/// An MkDocs site with the same pages.
const MKDOCS: &[(&str, &str)] = &[
    ("mkdocs.yml", "site_name: Harbour\n"),
    (
        "docs/index.md",
        "# Harbour\n\nSee the [guide](guide.md).\n",
    ),
    ("docs/guide.md", "# Guide\n\nMoor here.\n"),
    ("docs/harbour.ttl", ONTOLOGY),
];

fn write(source: &Path, files: &[(&str, &str)]) -> Result<()> {
    for (path, body) in files {
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().expect("a file in a folder"))?;
        std::fs::write(path, body)?;
    }
    Ok(())
}

/// Commit `source`, whose `origin` is a bare repository on this machine.
fn commit(source: &Path, bare: &Path) -> Result<()> {
    let git = family_repository::git;
    git(source, &["init", "-b", "main"])?;
    git(source, &["config", "core.autocrlf", "false"])?;
    git(source, &["add", "--all"])?;
    git(source, &["commit", "-m", "Harbour"])?;
    let bare = bare.to_str().expect("a UTF-8 path");
    git(source, &["clone", "--bare", ".", bare])?;
    git(source, &["remote", "add", "origin", bare])?;
    Ok(())
}

/// One project, built in two directories that share no name.
struct TwoBuilds {
    root: tempfile::TempDir,
}

impl TwoBuilds {
    const DIRECTORIES: [&str; 2] = ["first", "elsewhere/much deeper"];

    async fn of(prepare: impl Fn(&Path) -> Result<()>) -> Result<Self> {
        let builds = Self { root: tempfile::tempdir()? };
        for directory in Self::DIRECTORIES {
            let directory = builds.root.path().join(directory);
            // The name of the repository is part of the publication.
            let source = directory.join("harbour");
            std::fs::create_dir_all(&source)?;
            prepare(&source)?;
            let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
                .args(["build", "--offline"])
                .arg(&source)
                .arg("--output")
                .arg(directory.join("output"))
                .output()
                .await?;
            ensure!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        Ok(builds)
    }

    fn output(&self, directory: &str) -> PathBuf {
        self.root.path().join(directory).join("output")
    }

    /// Neither output names a local file, and both say the same.
    fn check(&self) -> Result<()> {
        let temporary = std::env::temp_dir();
        let local = LocalPaths::of(&[self.root.path(), &temporary])?;
        let [first, second] = Self::DIRECTORIES;
        let first = PublishedFiles::read(&self.output(first))?;
        let second = PublishedFiles::read(&self.output(second))?;
        for files in [&first, &second] {
            let named = files.naming(&local)?;
            assert!(named.is_empty(), "{}", named.join("\n"));
        }
        let names = |files: &PublishedFiles| {
            files.0.keys().cloned().collect::<Vec<_>>()
        };
        assert_eq!(names(&first), names(&second));
        let build = BuildIdentities::new()?;
        for (name, body) in &first.0 {
            let (one, other) = (
                build.removed_from(body),
                build.removed_from(&second.0[name]),
            );
            let differing: Vec<_> = one
                .iter()
                .zip(&other)
                .filter(|(one, other)| one != other)
                .take(3)
                .collect();
            assert!(
                one == other,
                "{name} depends on the directory: {differing:#?}"
            );
        }
        Ok(())
    }
}

/// What tells two builds of the same directory apart.
struct BuildIdentities {
    /// The random identities of build attempts and jobs.
    random:   Regex,
    /// The identities derived from those of an attempt.
    derived:  Regex,
    /// The digest of an archived graph, which holds such identities.
    archive:  Regex,
    /// An archived graph, one of its chunks, and the content or digest of
    /// either.
    /// The graph is compared as a file of its own.
    archived: Regex,
    chunk:    Regex,
    content:  Regex,
}

impl BuildIdentities {
    fn new() -> Result<Self> {
        Ok(Self {
            random:  Regex::new(
                "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}",
            )?,
            derived: Regex::new(
                "(urn:grapharch:(graph|snapshot|version|plan-entry|\
                 publication-plan|scope-plan|pinned-contribution|\
                 quality-issue|retained-quality-issue|quality-statement|\
                 reason-provenance|reason-revision):)[0-9a-f]{64}",
            )?,
            archive: Regex::new("(documentation\\.nq:)[0-9a-f]{64}")?,
            archived: Regex::new(
                "(?m)^<([^>]+)> <[^>]+#route> \"[^\"]*documentation\\.nq\"",
            )?,
            chunk: Regex::new("(?m)^<([^>]+)> <[^>]+#chunk> <([^>]+)>")?,
            content: Regex::new("(?m)^<([^>]+)> <[^>]+#(base64|contentDigest)> .*\n")?,
        })
    }

    /// The lines of `body` in a stable order, without these identities.
    fn removed_from(&self, body: &[u8]) -> Vec<String> {
        let archived: BTreeSet<_> = self
            .archived
            .captures_iter(body)
            .map(|found| found[1].to_vec())
            .collect();
        let chunks: BTreeSet<_> = self
            .chunk
            .captures_iter(body)
            .filter(|found| archived.contains(&found[1]))
            .map(|found| found[2].to_vec())
            .collect();
        let body = self.content.replace_all(body, |found: &Captures<'_>| {
            if chunks.contains(&found[1]) || archived.contains(&found[1]) {
                Vec::new()
            } else {
                found[0].to_vec()
            }
        });
        let body = self.random.replace_all(&body, &b"RANDOM"[..]);
        let body = self.derived.replace_all(&body, &b"${1}DERIVED"[..]);
        let body = self.archive.replace_all(&body, &b"${1}DERIVED"[..]);
        let mut lines: Vec<_> = body
            .split(|byte| *byte == b'\n')
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect();
        lines.sort();
        lines
    }
}

#[test]
fn a_path_is_not_found_within_base64() -> Result<()> {
    let root = tempfile::tempdir()?;
    let local = LocalPaths::of(&[root.path()])?;
    let path = root.path().display().to_string();
    for text in [format!("\"{path}/a\""), format!("<{path}>"), path.clone()] {
        assert!(
            local.mentioned_in(text.as_bytes()).is_some(),
            "{text}"
        );
    }
    assert!(local.mentioned_in(b"<file:///elsewhere/a>").is_some());
    let encoded = format!("Wn375Mnzj6/P{path}btP/0ebHoW");
    assert!(local.mentioned_in(encoded.as_bytes()).is_none());
    Ok(())
}

#[tokio::test]
async fn a_repository_with_a_local_remote_tells_nothing_about_its_directory()
-> Result<()> {
    TwoBuilds::of(|source| {
        write(source, REPOSITORY)?;
        commit(source, &source.with_file_name("harbour.git"))
    })
    .await?
    .check()
}

#[tokio::test]
async fn a_directory_without_git_tells_nothing_about_its_place() -> Result<()> {
    TwoBuilds::of(|source| write(source, REPOSITORY))
        .await?
        .check()
}

#[tokio::test]
async fn an_mkdocs_site_tells_nothing_about_its_directory() -> Result<()> {
    TwoBuilds::of(|source| {
        write(source, MKDOCS)?;
        commit(source, &source.with_file_name("harbour.git"))
    })
    .await?
    .check()
}

#[tokio::test]
async fn declared_targets_tell_nothing_about_their_directory() -> Result<()> {
    TwoBuilds::of(|source| harbour::write(source, &harbour::contained()))
        .await?
        .check()
}

#[tokio::test]
async fn a_hosted_specification_tells_nothing_about_its_directory() -> Result<()>
{
    TwoBuilds::of(|source| harbour::write(source, &harbour::hosted()))
        .await?
        .check()
}
