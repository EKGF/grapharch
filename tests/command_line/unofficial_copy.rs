//! Every page of a website that publishes an unofficial copy says so, and the
//! page of an ontology links to the official version of its file.
use {
    anyhow::{Result, ensure},
    std::{
        path::{Path, PathBuf},
        process::Command,
    },
};

const SETTINGS: &str = r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
[] a ga:Project ;
    ga:publisher <urn:forum> ;
    ga:unofficialCopyOf <https://www.example.org/spec/Tides/> .
<urn:forum> a artgov:Authority ;
    rdfs:label "Harbour Forum"@en ;
    artgov:authorityAcronym "HF" .
<https://www.example.org/spec/Tides/> dct:title "Tides"@en ;
    dct:publisher <urn:standards> .
<urn:standards> a artgov:Authority ;
    rdfs:label "Harbour Standards Group"@en ;
    artgov:authorityAcronym "HSG" .
"#;
const FILE: &str = "https://www.example.org/spec/Tides/1/Berths.ttl";
const SENTENCE: &str = "Convenience copy of Tides, made by HF.";

fn ontology(source: &str) -> String {
    format!(
        "@prefix ex: <https://example.org/berths#> .\n@prefix owl: \
         <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: \
         <http://www.w3.org/2000/01/rdf-schema#> .\n@prefix dct: \
         <http://purl.org/dc/terms/> .\n<https://example.org/berths> a \
         owl:Ontology ; rdfs:label \"Berths\"{source} .\nex:Berth a owl:Class \
         ; rdfs:label \"Berth\" ; rdfs:comment \"A place for a ship.\" .\n"
    )
}

/// The website of a copy whose ontology makes the statements `source`.
fn build(source: &str) -> Result<tempfile::TempDir> { build_with(source, "") }

/// The same, with more `definitions` of the project.
fn build_with(source: &str, definitions: &str) -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    for (name, text) in [
        ("README.md", "# Tides\n\nA copy.\n".to_owned()),
        (
            "guide.md",
            "# Guide\n\nHow to use it.\n".to_owned(),
        ),
        ("berths.ttl", ontology(source)),
        (
            ".grapharch/grapharch.ttl",
            format!("{SETTINGS}{definitions}"),
        ),
    ] {
        let path = root.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, text)?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline"])
        .current_dir(root.path())
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(root)
}

/// The HTML pages beneath `directory` that a reader sees, with their text.
fn pages(directory: &Path) -> Result<Vec<(PathBuf, String)>> {
    let mut pages = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            pages.extend(self::pages(&path)?);
        } else if path.extension().is_some_and(|kind| kind == "html") {
            let html = std::fs::read_to_string(&path)?;
            if !html.contains("http-equiv=\"refresh\"") {
                pages.push((path, html));
            }
        }
    }
    Ok(pages)
}

fn site(root: &tempfile::TempDir) -> PathBuf {
    root.path().join(".grapharch/output/site")
}

#[test]
fn every_page_says_that_the_website_is_a_copy() -> Result<()> {
    let root = build(&format!(" ; dct:source <{FILE}>"))?;
    let pages = pages(&site(&root))?;
    let official = "<a href=\"https://www.example.org/spec/Tides/\">example.\
                    org/spec/Tides</a>, published by Harbour Standards Group \
                    (HSG).";
    let file =
        format!("<a href=\"{FILE}\">example.org/spec/Tides/1/Berths.ttl</a>");
    let mut of_file = Vec::new();
    for (path, html) in &pages {
        assert_eq!(
            html.matches(SENTENCE).count(),
            1,
            "{}",
            path.display()
        );
        if html.contains(&file) {
            of_file.push(path);
        } else {
            assert!(html.contains(official), "{}", path.display());
        }
    }
    assert!(
        pages.iter().any(|(path, _)| path.ends_with("404.html")),
        "the page for an unknown address"
    );
    assert_eq!(
        of_file.len(),
        1,
        "only the page of the ontology links its file: {of_file:?}"
    );
    let index = std::fs::read_to_string(site(&root).join("search-index.json"))?;
    assert!(!index.contains("Convenience copy"));
    Ok(())
}

/// Without a source, or with several, no address is known to be the official
/// version of the file.
#[test]
fn an_ontology_without_one_source_links_the_official_work() -> Result<()> {
    for source in [
        String::new(),
        format!(" ; dct:source <{FILE}>, <https://www.example.org/other>"),
    ] {
        let root = build(&source)?;
        for (path, html) in pages(&site(&root))? {
            assert!(
                html.contains(
                    "Official version: <a \
                     href=\"https://www.example.org/spec/Tides/\">"
                ),
                "{source}: {}",
                path.display()
            );
        }
    }
    Ok(())
}

/// An unchanged copy says what its publisher wrote, so the project states the
/// official version of a file in its own definitions.
#[test]
fn the_source_that_the_project_states_comes_first() -> Result<()> {
    let stated = format!("<https://example.org/berths> dct:source <{FILE}> .");
    // Also on the page of a copy that the website lists as an external
    // vocabulary, which offers no downloads.
    let external = "\n<urn:overlay> a ga:SiteOverlay ; ga:vendored \
                    <https://example.org/berths> .";
    let root = build_with("", &format!("{stated}{external}"))?;
    let pages_of_file = pages(&site(&root))?
        .into_iter()
        .filter(|(_, html)| html.contains(&format!("<a href=\"{FILE}\">")))
        .map(|(_, html)| html)
        .collect::<Vec<_>>();
    assert_eq!(pages_of_file.len(), 1);
    assert!(pages_of_file[0].contains("copy of an external vocabulary"));
    for source in [
        String::new(),
        " ; dct:source <https://www.example.org/draft>".to_owned(),
        " ; dct:source <https://www.example.org/draft>, \
         <https://www.example.org/other>"
            .to_owned(),
        // Both state the same.
        format!(" ; dct:source <{FILE}>"),
    ] {
        let root = build_with(&source, &stated)?;
        let of_file = pages(&site(&root))?
            .into_iter()
            .filter(|(_, html)| html.contains(&format!("<a href=\"{FILE}\">")))
            .count();
        assert_eq!(of_file, 1, "{source}");
    }
    Ok(())
}

/// The specification of an ontology is built apart from the website, and says
/// the same on its pages and in its PDF.
#[test]
fn a_specification_says_that_it_is_a_copy() -> Result<()> {
    let root = build(" ; dct:issued \"2026-01-02\"")?;
    let specification = site(&root).join("spec/berths");
    let pages = pages(&specification)?;
    ensure!(
        !pages.is_empty(),
        "no specification of the ontology"
    );
    for (path, html) in &pages {
        assert_eq!(
            html.matches(SENTENCE).count(),
            1,
            "{}",
            path.display()
        );
        assert!(
            html.contains("href=\"https://www.example.org/spec/Tides/\""),
            "{}",
            path.display()
        );
    }
    Ok(())
}
