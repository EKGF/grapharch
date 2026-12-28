//! A repository that only states its family, in the form that the
//! documentation shows, configures nothing else: it has the website that it
//! would have without the file.
use {
    anyhow::{Result, ensure},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        process::{Command, Output},
    },
};

const FILE: &str = ".grapharch/grapharch.ttl";
const PREFIXES: &str = "@prefix artgov: \
                        <https://ekgf.org/ontology/artifact-governance#> .\n\
                        @prefix ga: <https://ekgf.org/ontology/grapharch#> \
                        .\n@prefix dct: <http://purl.org/dc/terms/> .\n";
const FAMILY: &str = "<https://github.com/example/harbour> a \
                      artgov:Repository ; artgov:inFamily \
                      <urn:uuid:5c5a4e0e-6b0c-4d0e-9d0a-0e6f1b1f0a01> .\n";
const NOTHING_DECLARED: &str = "declares no ga:Project and no ga:SiteOverlay";

/// A checkout of `origin`. The files that a test adds are not committed, so
/// every checkout has the same commit.
struct Checkout(tempfile::TempDir);

impl Checkout {
    /// The directory, whose name a website without a remote shows.
    fn path(&self) -> PathBuf { self.0.path().join("harbour") }

    /// The files without Git, such as those of a source archive.
    fn archive() -> Result<Self> {
        let checkout = Self(tempfile::tempdir()?);
        checkout.write("README.md", "# Harbour\n\nA [guide](guide.md).\n")?;
        checkout.write("guide.md", "# Guide\n\nTie up here.\n")?;
        checkout.write(
            "berth.ttl",
            "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
             <http://www.w3.org/2000/01/rdf-schema#> .\n<urn:example:Berth> \
             a owl:Class ; rdfs:label \"Berth\" .\n",
        )?;
        Ok(checkout)
    }

    fn of(origin: Option<&str>) -> Result<Self> {
        let checkout = Self::archive()?;
        checkout.git(&["init", "-q", "--initial-branch=main"])?;
        checkout.git(&["add", "."])?;
        checkout.git(&["commit", "-q", "-m", "one"])?;
        if let Some(origin) = origin {
            checkout.git(&["remote", "add", "origin", origin])?;
        }
        // Every checkout has a change, with or without a statement.
        checkout.write("notes.txt", "Not published.\n")?;
        Ok(checkout)
    }

    /// A checkout of the repository that the statements are about.
    fn harbour() -> Result<Self> {
        Self::of(Some("git@github.com:Example/Harbour.git"))
    }

    fn write(&self, name: &str, text: &str) -> Result<()> {
        let path = self.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap())?;
        Ok(std::fs::write(path, text)?)
    }

    fn stating(self, name: &str, text: &str) -> Result<Self> {
        self.write(name, &format!("{PREFIXES}{text}"))?;
        Ok(self)
    }

    fn git(&self, arguments: &[&str]) -> Result<()> {
        let output = Command::new("git")
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
            .args(arguments)
            .env("GIT_AUTHOR_DATE", "2026-01-02T03:04:05Z")
            .env("GIT_COMMITTER_DATE", "2026-01-02T03:04:05Z")
            .current_dir(self.path())
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    fn run(&self, output: &Path) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            // Without it, the listing gives some examples of each kind only.
            .args(["--verbose", "build", "--offline", "--output"])
            .arg(output)
            .current_dir(self.path())
            .output()?)
    }

    /// The published files, without those that record the run and those with
    /// the issues: offline, a missing menu is one when a family is stated.
    fn site(&self) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
        let output = tempfile::tempdir()?;
        let result = self.run(output.path())?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let root = output.path().join("site");
        let mut files = BTreeMap::new();
        let mut directories = vec![root.clone()];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(directory)? {
                let path = entry?.path();
                let name = path.to_string_lossy();
                if path.is_dir() {
                    directories.push(path);
                } else if !name.ends_with(".nq") &&
                    !name.ends_with("manifest.yaml") &&
                    !name.contains("quality-issues")
                {
                    files.insert(
                        path.strip_prefix(&root)?.to_owned(),
                        Self::comparable(&path)?,
                    );
                }
            }
        }
        Ok(files)
    }

    /// The content of a file without the name of the graph's revision, which
    /// holds the statements about the repository, and the count of issues. A
    /// PDF compresses that name, so only its presence counts.
    fn comparable(path: &Path) -> Result<Vec<u8>> {
        if path.extension().is_some_and(|extension| extension == "pdf") {
            return Ok(Vec::new());
        }
        let varying = regex::bytes::Regex::new(
            r"urn:grapharch:snapshot:[0-9a-f]{64}|Quality issues \([0-9]+\)",
        )?;
        Ok(varying
            .replace_all(&std::fs::read(path)?, &b"-"[..])
            .into_owned())
    }

    /// The statements that the build reports as without effect.
    fn unusable(&self) -> Result<Vec<String>> {
        let output = tempfile::tempdir()?;
        let result = self.run(output.path())?;
        let log = String::from_utf8_lossy(&result.stderr).into_owned();
        ensure!(result.status.success(), "{log}");
        Ok(log
            .lines()
            .filter(|line| line.contains("unusable-grapharch-hint"))
            .map(str::to_owned)
            .collect())
    }

    fn error(&self) -> Result<String> {
        let output = tempfile::tempdir()?;
        let result = self.run(output.path())?;
        ensure!(!result.status.success(), "the build succeeded");
        Ok(String::from_utf8_lossy(&result.stderr).into_owned())
    }
}

fn assert_same(
    one: &BTreeMap<PathBuf, Vec<u8>>,
    other: &BTreeMap<PathBuf, Vec<u8>>,
    what: &str,
) {
    assert!(one.keys().eq(other.keys()), "{what}");
    let changed: Vec<_> = one
        .iter()
        .filter(|(path, content)| other[*path] != **content)
        .map(|(path, _)| path.display().to_string())
        .collect();
    assert!(changed.is_empty(), "{what}: {changed:#?}");
}

#[test]
fn statements_about_the_repository_leave_the_website_as_it_is() -> Result<()> {
    let without = Checkout::harbour()?.site()?;
    for (what, text) in [
        ("a family", FAMILY),
        (
            "a module",
            "<https://github.com/example/harbour> a artgov:Repository ; \
             artgov:inModule <urn:example:cranes> .\n",
        ),
        (
            "another spelling of the address",
            "<https://github.com/example/harbour.git> artgov:inFamily \
             <urn:example:tools> .\n",
        ),
        (
            "its entry in the menu",
            "<https://github.com/example/harbour> a artgov:Repository ; \
             artgov:inFamily <urn:example:tools> ; dct:title \"Port\" ; \
             dct:description \"Where ships tie up.\" ; ga:publicationUrl \
             <https://port.example.org/> .\n",
        ),
    ] {
        let with = Checkout::harbour()?.stating(FILE, text)?.site()?;
        assert_same(&without, &with, what);
    }
    Ok(())
}

#[test]
fn the_statement_stands_beside_other_configuration() -> Result<()> {
    for kind in ["ga:SiteOverlay", "ga:Project"] {
        let configuration =
            format!("[] a {kind} ; dct:title \"Port of Call\" .\n");
        let alone =
            Checkout::harbour()?.stating(FILE, &configuration)?.site()?;
        let home = String::from_utf8_lossy(&alone[Path::new("index.html")])
            .into_owned();
        assert!(home.contains("Port of Call"), "{kind}: {home}");
        let together = Checkout::harbour()?
            .stating(FILE, &format!("{configuration}{FAMILY}"))?
            .site()?;
        assert_same(&alone, &together, kind);
        let apart = Checkout::harbour()?
            .stating(FILE, &configuration)?
            .stating(".grapharch/repository.ttl", FAMILY)?
            .site()?;
        assert_same(&alone, &apart, kind);
    }
    Ok(())
}

/// The menu reads what a file states about its repository, so none of it is
/// reported as without effect. A mistake beside it still is.
#[test]
fn only_a_mistake_beside_the_statements_is_reported() -> Result<()> {
    let entry = "<https://github.com/example/harbour> a artgov:Repository ; \
                 artgov:inFamily <urn:example:tools> ; artgov:inModule \
                 <urn:example:cranes> ; dct:title \"Port\" ; dct:description \
                 \"Where ships tie up.\" ; ga:publicationUrl \
                 <https://port.example.org/> .\n";
    let alone = Checkout::harbour()?.stating(FILE, entry)?.unusable()?;
    assert!(alone.is_empty(), "{alone:#?}");
    // In two parts, because every whole name must be declared.
    let misspelled = concat!("ga:", "tagLine");
    let beside = format!(
        "{entry}[] a ga:SiteOverlay ; {misspelled} \"Mind the tide\" .\n"
    );
    let reported = Checkout::harbour()?.stating(FILE, &beside)?.unusable()?;
    assert_eq!(reported.len(), 1, "{reported:#?}");
    assert!(
        reported[0].contains(&format!("the {misspelled} in {FILE}")),
        "{reported:#?}"
    );
    Ok(())
}

/// A copy that is not the repository that the file names.
type Copy = fn() -> Result<Checkout>;

#[test]
fn a_copy_of_the_repository_has_the_website_without_the_file() -> Result<()> {
    let copies: [(&str, Copy); 3] = [
        ("a fork", || {
            Checkout::of(Some("https://github.com/someone/harbour.git"))
        }),
        ("no remote", || Checkout::of(None)),
        ("no Git", Checkout::archive),
    ];
    let entry = FAMILY.replace(
        "a artgov:Repository",
        "a artgov:Repository ; dct:title \"Port\" ; ga:publicationUrl \
         <https://port.example.org/>",
    );
    for (what, copy) in copies {
        let without = copy()?.site()?;
        let with = copy()?.stating(FILE, &entry)?.site()?;
        assert_same(&without, &with, what);
    }
    Ok(())
}

#[test]
fn a_repository_on_another_host_is_described_too() -> Result<()> {
    let origin = "https://git.example.org/example/harbour";
    let checkout = || Checkout::of(Some(origin));
    let with = checkout()?
        .stating(
            FILE,
            &FAMILY.replace("github.com", "git.example.org"),
        )?
        .site()?;
    assert_same(&checkout()?.site()?, &with, "another host");
    Ok(())
}

#[test]
fn a_file_about_nothing_relevant_is_an_error() -> Result<()> {
    let nothing = "<urn:example:x> dct:title \"Port\" .\n";
    for (what, checkout) in [
        ("a clone", Checkout::harbour()?),
        ("no Git", Checkout::archive()?),
    ] {
        let error = checkout.stating(FILE, nothing)?.error()?;
        assert!(
            error.contains(NOTHING_DECLARED),
            "{what}: {error}"
        );
    }
    // A description of a repository excuses its own file only.
    let error = Checkout::harbour()?
        .stating(FILE, FAMILY)?
        .stating(".grapharch/theme.ttl", nothing)?
        .error()?;
    assert!(
        error.contains(&format!(
            ".grapharch/theme.ttl {NOTHING_DECLARED}"
        )),
        "{error}"
    );
    Ok(())
}
