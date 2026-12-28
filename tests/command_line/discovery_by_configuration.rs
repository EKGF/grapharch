//! A website has the same data, ontologies, schemas and code in its chapters
//! whether or not a `ga:Project` declares it.
use {
    anyhow::{Result, ensure},
    std::{collections::BTreeSet, path::Path},
    tokio::process::Command,
};

const PROJECT: &str = r#"
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <https://example.org/harbour#> .
ex:site a ga:Project ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:target ex:website .
ex:scope a ga:Scope . ex:profile a ga:Profile .
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
"#;
/// Files of every kind that has a home in the Data or the Code chapter.
const FILES: [(&str, &str); 17] = [
    ("index.md", "# Harbour\n"),
    ("pyproject.toml", "[project]\nname = \"harbour\"\n"),
    ("harbour/crane.py", "class Crane:\n    \"\"\"Lifts.\"\"\"\n"),
    ("tools/dredge.rs", "//! Dredges.\n\npub struct Dredge;\n"),
    ("ferry/Cargo.toml", "[package]\nname = \"ferry\"\n"),
    // Not in the module tree of its package, so not published.
    ("ferry/tests/data/rope.rs", "pub struct Rope;\n"),
    (
        "data/turtle.ttl",
        "<https://example.org/a> a <https://example.org/Berth> .\n",
    ),
    (
        "data/triples.nt",
        "<https://example.org/b> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <https://example.org/Berth> .\n",
    ),
    (
        "data/quads.nq",
        "<https://example.org/c> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <https://example.org/Berth> .\n",
    ),
    (
        "data/graphs.trig",
        "<https://example.org/d> a <https://example.org/Berth> .\n",
    ),
    (
        "data/notation.n3",
        "<https://example.org/e> a <https://example.org/Berth> .\n",
    ),
    (
        "data/linked.jsonld",
        r#"{"@id":"https://example.org/f","@type":"https://example.org/Berth"}"#,
    ),
    (
        "data/terms.owl",
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:owl="http://www.w3.org/2002/07/owl#"><owl:Ontology rdf:about="https://example.org/terms"/><owl:Class rdf:about="https://example.org/terms#Quay"/></rdf:RDF>"#,
    ),
    (
        "data/functional.ofn",
        "Prefix(owl:=<http://www.w3.org/2002/07/owl#>)\nOntology(<https://example.org/functional>\nDeclaration(Class(<https://example.org/functional#Pier>)))\n",
    ),
    ("data/berths.csv", "berth,depth\nA1,12\n"),
    ("data/tides.json", "[{\"tide\": 3}]"),
    (
        "schemas/berth.schema.json",
        r#"{"title":"Berth","type":"object","properties":{"depth":{"type":"number"}}}"#,
    ),
];

/// The pages of the Data and Code chapters of the website that a build of
/// [`FILES`] and `more` makes.
async fn pages(more: &[(&str, &str)]) -> Result<BTreeSet<String>> {
    let root = tempfile::tempdir()?;
    for (path, text) in FILES.iter().chain(more) {
        let path = root.path().join("source").join(path);
        std::fs::create_dir_all(path.parent().expect("beneath the source"))?;
        std::fs::write(path, text)?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "--verbose", "source", "--output"])
        .arg("output")
        .current_dir(root.path())
        .output()
        .await?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let site = root.path().join("output/site");
    let mut found = BTreeSet::new(); // bounded: one small site.
    let mut directories = vec![site.join("data"), site.join("code")]; // bounded: one small site.
    while let Some(directory) = directories.pop() {
        if !directory.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                directories.push(path);
            } else if path.extension().is_some_and(|kind| kind == "html") {
                found.insert(address(&site, &path)?);
            }
        }
    }
    Ok(found)
}

fn address(site: &Path, page: &Path) -> Result<String> {
    Ok(page.strip_prefix(site)?.display().to_string())
}

#[tokio::test]
async fn a_project_has_the_data_that_a_build_without_one_finds() -> Result<()> {
    let inferred = pages(&[]).await?;
    let declared = pages(&[("grapharch.ttl", PROJECT)]).await?;
    for name in [
        "turtle",
        "triples",
        "quads",
        "graphs",
        "notation",
        "linked",
        "terms",
        "functional",
        "berths",
        "tides",
        "berth",
        "crane",
        "dredge",
    ] {
        ensure!(
            inferred.iter().any(|page| page.contains(name)),
            "{name} has no page in {inferred:#?}"
        );
    }
    let missing: Vec<_> = inferred.difference(&declared).collect(); // bounded: one small site.
    let other: Vec<_> = declared.difference(&inferred).collect(); // bounded: as above.
    ensure!(
        missing.is_empty() && other.is_empty(),
        "only without a project: {missing:#?}; only with one: {other:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_project_can_exclude_a_file_of_any_kind() -> Result<()> {
    let project = PROJECT.replace(
        "ga:target ex:website .",
        "ga:target ex:website ; ga:excludeSourcePattern \"data/*.owl\", \
         \"schemas/**\" .",
    );
    let pages = pages(&[("grapharch.ttl", &project)]).await?;
    ensure!(
        pages.iter().any(|page| page.contains("functional")) &&
            !pages.iter().any(|page| page.contains("terms.owl")) &&
            !pages.iter().any(|page| page.contains("schema")),
        "{pages:#?}"
    );
    Ok(())
}
