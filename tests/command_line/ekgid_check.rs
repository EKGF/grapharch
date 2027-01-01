//! Every build checks the EKGID of each use case, story, persona, outcome
//! and data element. One that is missing, wrong or used for two things is an
//! error with its file; the pages are still built, only `--strict` fails
//! the build, and no source file changes.
use {
    anyhow::Result,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        process::Output,
    },
    tokio::process::Command,
};

const PREFIXES: &str =
    "\
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix story: <https://ekgf.org/ontology/story#> \
     .
@prefix persona: <https://ekgf.org/ontology/persona#> .
@prefix outcome: <https://ekgf.org/ontology/outcome#> \
     .
@prefix data-element: <https://ekgf.org/ontology/data-element#> .
@prefix \
     annotation: <https://ekgf.org/ontology/annotation#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> \
     .
";

/// EKGIDs made once for these tests.
const OPERATIONS: &str = "urn:uuid:019b74f0-5b10-7c3e-9b52-4d8e6a10c3f7";
const BERTHS: &str = "urn:uuid:019b74f0-5b11-7a01-8d04-91b6f2a7e350";
const MASTER: &str = "urn:uuid:019b74f0-5b12-7e02-a4c3-6d8f1b3e5a79";
const WAITING: &str = "urn:uuid:019b74f0-5b13-7d95-9f27-0e4a6c8b1d53";
const MOORING: &str = "urn:uuid:019b74f0-5b14-7a6c-b1e9-3c5d7f0a2b48";
const BERTH_NAME: &str = "urn:uuid:019b74f0-5b15-7f3e-8a41-7b2c9d0e1f63";

struct Harbour {
    root: tempfile::TempDir,
}

impl Harbour {
    /// A repository with one valid use case, `Operations`.
    fn new() -> Result<Self> {
        let harbour = Self { root: tempfile::tempdir()? };
        harbour.write("README.md", "# Harbour\n\nA small harbour.\n")?;
        harbour.turtle(
            "operations/use-case.ttl",
            &format!(
                "<{OPERATIONS}> a uc:UseCase ; annotation:slug \"operations\" \
                 ; rdfs:label \"Operations\" ; rdfs:comment \"Everything that \
                 happens at the quay.\" ."
            ),
        )?;
        Ok(harbour)
    }

    fn source(&self) -> PathBuf { self.root.path().join("source") }

    fn site(&self) -> PathBuf { self.root.path().join("output/site") }

    fn write(&self, path: &str, text: &str) -> Result<()> {
        let path = self.source().join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        Ok(std::fs::write(path, text)?)
    }

    fn turtle(&self, path: &str, text: &str) -> Result<()> {
        self.write(path, &format!("{PREFIXES}{text}\n"))
    }

    /// A use case below Operations, in a directory of its own.
    fn case(&self, directory: &str, subject: &str, label: &str) -> Result<()> {
        self.turtle(
            &format!("operations/{directory}/use-case.ttl"),
            &format!(
                "{subject} a uc:UseCase ; annotation:slug \"{directory}\" ; \
                 rdfs:label \"{label}\" ; rdfs:comment \"About {label}.\" ; \
                 uc:partOf <{OPERATIONS}> ."
            ),
        )
    }

    async fn build(&self, flag: Option<&str>) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .args(flag)
            .arg(self.source())
            .arg("--output")
            .arg(self.root.path().join("output"))
            .output()
            .await?)
    }

    /// The text of the report of a lenient build, which succeeds.
    async fn report(&self) -> Result<String> {
        let output = self.build(None).await?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        self.read_report()
    }

    fn read_report(&self) -> Result<String> {
        let html =
            std::fs::read_to_string(self.site().join("quality-issues.html"))?;
        let document = scraper::Html::parse_document(&html);
        Ok(document
            .root_element()
            .text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "))
    }

    /// Whether a page of the website has `title` as its heading.
    fn has_page(&self, title: &str) -> bool {
        let mut pages = Vec::new();
        files(&self.site(), &mut pages);
        let heading = scraper::Selector::parse("h1").unwrap();
        pages
            .iter()
            .filter(|path| path.extension().is_some_and(|e| e == "html"))
            .any(|path| {
                let html = std::fs::read_to_string(path).unwrap();
                scraper::Html::parse_document(&html)
                    .select(&heading)
                    .any(|h1| h1.text().collect::<String>().trim() == title)
            })
    }

    /// Every source file with its bytes.
    fn sources(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = Vec::new();
        files(&self.source(), &mut found);
        found
            .into_iter()
            .map(|path| {
                let bytes = std::fs::read(&path).unwrap();
                (path, bytes)
            })
            .collect()
    }
}

fn files(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// `report` says each of `texts`.
fn says(report: &str, texts: &[&str]) {
    for text in texts {
        assert!(
            report.contains(text),
            "{text} is not in: {report}"
        );
    }
}

#[tokio::test]
async fn things_with_an_ekgid_of_version_7_pass_a_strict_build() -> Result<()> {
    let harbour = Harbour::new()?;
    harbour.case("berths", &format!("<{BERTHS}>"), "Berths")?;
    harbour.turtle(
        "operations/berths/stories/moor/story.ttl",
        &format!(
            "<{MOORING}> a story:Story ; rdfs:label \"Moor a vessel\" ; \
             rdfs:comment \"Ties a vessel to its berth.\" ; \
             story:partOfUseCase <{BERTHS}> ; story:playedBy <{MASTER}> ; \
             story:contributesTo <{WAITING}> ."
        ),
    )?;
    harbour.turtle(
        "reference/people.ttl",
        &format!(
            "<{MASTER}> a persona:Persona ; rdfs:label \"Harbour master\" ; \
             rdfs:comment \"Decides where each vessel lies.\" .
             <{WAITING}> a outcome:Outcome ; rdfs:label \"No vessel waits\" ; \
             rdfs:comment \"Every vessel has a berth on arrival.\" .
             <{BERTH_NAME}> a data-element:DataElement ; rdfs:label \"Berth \
             name\" ; rdfs:comment \"What a berth is called.\" ; \
             data-element:usedInUseCase <{BERTHS}> .
             # A link to a thing states no type, so it defines nothing.
             <{BERTHS}> uc:usedIn <{OPERATIONS}> ."
        ),
    )?;
    let output = harbour.build(Some("--strict")).await?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("ekgid-"), "{stderr}");
    assert!(harbour.has_page("Berths"));
    Ok(())
}

#[tokio::test]
async fn an_identifier_that_is_no_ekgid_is_an_error_with_its_file_and_reason()
-> Result<()> {
    let harbour = Harbour::new()?;
    harbour.case(
        "random",
        "<urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e>",
        "Random",
    )?;
    harbour.case(
        "named",
        "<urn:uuid:2ed6657d-e927-568b-95e1-2665a8aea6a2>",
        "Named",
    )?;
    harbour.case(
        "capitals",
        "<urn:uuid:019B74F0-5B16-7E02-A4C3-6D8F1B3E5A79>",
        "Capitals",
    )?;
    harbour.case(
        "address",
        "<https://harbour.example/id/address>",
        "Address",
    )?;
    harbour.turtle(
        "reference/people.ttl",
        "<https://harbour.example/id/pilot> a persona:Persona ; rdfs:label \
         \"Pilot\" .
         [] a outcome:Outcome ; rdfs:label \"Safe arrival\" .",
    )?;
    let before = harbour.sources();
    let report = harbour.report().await?;
    says(&report, &[
        "ekgid-wrong",
        "operations/random/use-case.ttl",
        "the identifier urn:uuid:0b0e6c1e-5d3a-4f6b-9c1d-2e7a8b9c0d1e of a \
         use case is no EKGID: it is a UUID of version 4, and an EKGID is of \
         version 7",
        "operations/named/use-case.ttl",
        "it is a UUID of version 5, and an EKGID is of version 7",
        "operations/capitals/use-case.ttl",
        "the identifier urn:uuid:019B74F0-5B16-7E02-A4C3-6D8F1B3E5A79 of a \
         use case is no EKGID: it has capitals, and an EKGID is in lower case",
        "operations/address/use-case.ttl",
        "the identifier https://harbour.example/id/address of a use case is \
         no EKGID: it is a web address, and an EKGID is a UUID URN",
        "the identifier https://harbour.example/id/pilot of a persona is no \
         EKGID",
        "reference/people.ttl",
        "ekgid-missing",
        "an outcome is a blank node, which has no identifier that others can \
         use",
        "grapharch ekgid",
    ]);
    // The valid use case is not reported.
    assert!(
        !report.contains(&format!("identifier {OPERATIONS}")),
        "{report}"
    );
    // The page of each thing is still built.
    for title in ["Operations", "Random", "Named", "Capitals", "Address"] {
        assert!(harbour.has_page(title), "{title} has no page");
    }
    // No source file has changed, and none was added.
    assert_eq!(harbour.sources(), before);
    Ok(())
}

#[tokio::test]
async fn a_wrong_ekgid_fails_only_a_strict_build_which_is_still_published()
-> Result<()> {
    let harbour = Harbour::new()?;
    harbour.case(
        "address",
        "<https://harbour.example/id/address>",
        "Address",
    )?;
    let before = harbour.sources();
    let lenient = harbour.build(None).await?;
    let stderr = String::from_utf8_lossy(&lenient.stderr);
    assert!(lenient.status.success(), "{stderr}");
    assert!(
        stderr.contains("error: ekgid-wrong: ") &&
            stderr.contains("operations/address/use-case.ttl"),
        "{stderr}"
    );
    let strict = harbour.build(Some("--strict")).await?;
    let stderr = String::from_utf8_lossy(&strict.stderr);
    assert!(!strict.status.success(), "{stderr}");
    assert!(stderr.contains("ekgid-wrong"), "{stderr}");
    assert!(harbour.has_page("Address"));
    says(&harbour.read_report()?, &[
        "ekgid-wrong",
        "operations/address/use-case.ttl",
    ]);
    assert_eq!(harbour.sources(), before);
    Ok(())
}

#[tokio::test]
async fn an_ekgid_that_two_files_define_is_reported_with_both_files()
-> Result<()> {
    let harbour = Harbour::new()?;
    harbour.case("berths", &format!("<{BERTHS}>"), "Berths")?;
    // A copy of a use case that kept the EKGID of the original.
    harbour.case("customs", &format!("<{BERTHS}>"), "Customs")?;
    // One EKGID for a persona and for an outcome.
    harbour.turtle(
        "reference/people.ttl",
        &format!(
            "<{MASTER}> a persona:Persona ; rdfs:label \"Harbour master\" ."
        ),
    )?;
    harbour.turtle(
        "reference/outcomes.ttl",
        &format!(
            "<{MASTER}> a outcome:Outcome ; rdfs:label \"No vessel waits\" ."
        ),
    )?;
    let before = harbour.sources();
    let report = harbour.report().await?;
    says(&report, &[
        "ekgid-duplicate",
        &format!(
            "the EKGID {BERTHS} identifies 2 things: a use case in \
             operations/berths/use-case.ttl and a use case in \
             operations/customs/use-case.ttl"
        ),
        &format!(
            "the EKGID {MASTER} identifies 2 things: an outcome in \
             reference/outcomes.ttl and a persona in reference/people.ttl"
        ),
    ]);
    assert!(!report.contains("ekgid-wrong"), "{report}");
    assert!(
        !report.contains(&format!("EKGID {OPERATIONS}")),
        "{report}"
    );
    assert!(harbour.has_page("Operations"));
    assert_eq!(harbour.sources(), before);
    let strict = harbour.build(Some("--strict")).await?;
    assert!(!strict.status.success());
    Ok(())
}

#[tokio::test]
async fn a_thing_of_a_subclass_needs_an_ekgid_too() -> Result<()> {
    let harbour = Harbour::new()?;
    harbour.turtle(
        "reference/people.ttl",
        "@prefix h: <https://harbour.example/id/> .
         h:Official rdfs:subClassOf persona:Persona .
         h:Inspector rdfs:subClassOf h:Official .
         h:inspector-of-customs a h:Inspector ; rdfs:label \"Inspector\" .",
    )?;
    let report = harbour.report().await?;
    says(&report, &[
        "ekgid-wrong",
        "reference/people.ttl",
        "the identifier https://harbour.example/id/inspector-of-customs of a \
         persona is no EKGID",
    ]);
    Ok(())
}
