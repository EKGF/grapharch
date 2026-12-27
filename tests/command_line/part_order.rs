//! The order of the parts of a page never stops the build of what a
//! repository ordinarily has. A project that leaves the order of its own
//! parts open is told in which file, which values, and what to do.
use {
    anyhow::{Result, ensure},
    std::process::Output,
    tokio::process::Command,
};

/// A copied ontology whose file also describes a term of another one.
const COPIED: [(&str, &str); 3] = [
    ("index.md", "# Harbour\n"),
    (
        ".grapharch/project.ttl",
        r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:example:overlay> a ga:SiteOverlay ;
  ga:vendored <https://example.test/harbour/> .
"#,
    ),
    (
        "harbour.ttl",
        r#"@prefix hb: <https://example.test/harbour/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
hb: a owl:Ontology ; rdfs:label "Harbour ontology"@en .
hb:Berth a owl:Class ; rdfs:label "berth"@en ; rdfs:isDefinedBy hb: .
<https://example.test/ships/Ship> a owl:Class ; rdfs:label "ship"@en ;
  rdfs:isDefinedBy <https://example.test/ships/> .
"#,
    ),
];

/// A website with one component for two pages, whose orders `ORDERS` states.
const PROJECT: &str = r#"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix ex: <https://example.org/harbour#> .
ex:site a ga:Project ; dct:title "Harbour" ; ga:target ex:website .
ex:scope a ga:Scope ; ga:include <urn:harbour:berth>, <urn:harbour:quay> .
ex:profile a ga:Profile ; ga:placement ex:place .
ex:place a ga:Placement ; ga:component ex:part ; ga:order 900 .
ex:part a ga:Component ; dct:title "Berths and quays" ;
  ga:fragment <urn:harbour:berths>, <urn:harbour:quays> .
ORDERS
ex:website a ga:Target ; dct:title "Harbour" ; ga:scope ex:scope ;
  ga:profile ex:profile ; ga:renderer ga:WebsiteRenderer ;
  ga:destination "site" .
"#;
const BERTHS: &str = "---\ntitle: Berths\ngrapharch:\n  fragment: \
                      urn:harbour:berths\n  subject: \
                      urn:harbour:berth\n---\nA berth.\n";
const QUAYS: &str = "---\ntitle: Quays\ngrapharch:\n  fragment: \
                     urn:harbour:quays\n  subject: urn:harbour:quay\n---\nA \
                     quay.\n";

async fn build(files: &[(&str, &str)]) -> Result<(tempfile::TempDir, Output)> {
    let root = tempfile::tempdir()?;
    for (path, text) in files {
        let path = root.path().join("source").join(path);
        std::fs::create_dir_all(path.parent().expect("beneath the source"))?;
        std::fs::write(path, text)?;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["build", "--offline", "source", "--output", "output"])
        .current_dir(root.path())
        .output()
        .await?;
    Ok((root, output))
}

/// The error of a build of the two pages with `orders`.
async fn refusal(orders: &str) -> Result<String> {
    let project = PROJECT.replace("ORDERS", orders);
    let (_root, output) = build(&[
        ("index.md", "# Harbour\n"),
        ("berths.md", BERTHS),
        ("quays.md", QUAYS),
        ("grapharch.ttl", &project),
    ])
    .await?;
    ensure!(!output.status.success(), "the build must end");
    Ok(String::from_utf8(output.stderr)?)
}

#[tokio::test]
async fn a_copied_ontology_can_describe_terms_of_another() -> Result<()> {
    let (root, output) = build(&COPIED).await?;
    let log = String::from_utf8_lossy(&output.stderr);
    ensure!(output.status.success(), "{log}");
    ensure!(!log.contains("undecided-order"), "{log}");
    let mut pages = vec![root.path().join("output/site")]; // bounded: one small site.
    while let Some(path) = pages.pop() {
        if path.is_dir() {
            for entry in std::fs::read_dir(path)? {
                pages.push(entry?.path());
            }
        } else if path.extension().is_some_and(|kind| kind == "html") {
            let html = std::fs::read_to_string(&path)?;
            let article = html.split("<article").nth(1).unwrap_or_default();
            // The page has the notice, and then the note as a warning.
            if let (Some(notice), Some(note)) = (
                article.find("a copy of an external vocabulary"),
                article.find("undeclared-ontology"),
            ) {
                ensure!(notice < note, "{}", path.display());
                ensure!(!article.contains("[!WARNING]"), "{article}");
                return Ok(());
            }
        }
    }
    anyhow::bail!("no page has the notice and the note")
}

#[tokio::test]
async fn equal_orders_in_a_project_are_explained() -> Result<()> {
    let error = refusal(
        "<urn:harbour:berths> ga:order 1 .\n<urn:harbour:quays> ga:order 1 .",
    )
    .await?;
    for part in [
        "grapharch.ttl",
        "Berths and quays",
        "berths.md",
        "quays.md",
        "ga:order 1",
        "different ga:order",
    ] {
        ensure!(error.contains(part), "{part} is not in: {error}");
    }
    Ok(())
}

#[tokio::test]
async fn missing_orders_in_a_project_are_explained() -> Result<()> {
    let error = refusal("").await?;
    for part in [
        "grapharch.ttl",
        "berths.md",
        "quays.md",
        "no ga:order",
        "different ga:order",
    ] {
        ensure!(error.contains(part), "{part} is not in: {error}");
    }
    Ok(())
}
