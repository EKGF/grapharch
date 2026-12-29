//! Upstream vocabularies with annotation gaps still publish: an empty
//! literal, as W3C publishes `rdfs:comment ""@en` in PROV-O, reads as absent,
//! and a project or site overlay can declare the severity of an issue code so
//! such gaps do not trip a strict build. Missing labels and definitions are
//! reported for the project's own terms only: not for those of a vocabulary
//! it uses, nor for resources whose only name is a UUID.
use {
    anyhow::Result,
    std::{collections::BTreeSet, path::Path},
    tokio::process::Command,
};

fn write(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

async fn build(root: &Path, extra: &[&str]) -> Result<std::process::Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(root.join("source"))
        .arg("--output")
        .arg(root.join("output"))
        .arg("--offline")
        .args(extra)
        .output()
        .await?)
}

const PROV: &str = r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix prov: <http://www.w3.org/ns/prov#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
<http://www.w3.org/ns/prov-o#> a owl:Ontology ; rdfs:label "PROV-O"@en ;
    rdfs:comment ""@en .
prov:Entity a owl:Class ; rdfs:label "Entity"@en ; rdfs:comment ""@en ;
    rdfs:isDefinedBy <http://www.w3.org/ns/prov-o#> .
prov:EntityShape a sh:NodeShape ; rdfs:label "Entity shape"@en ;
    rdfs:comment "   "@en ; sh:targetClass prov:Entity ;
    sh:sparql [ a sh:SPARQLConstraint ; rdfs:comment ""@en ;
        sh:select "SELECT $this WHERE { }" ] .
"#;

#[tokio::test]
async fn empty_annotation_literals_read_as_absent() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "source/prov.ttl", PROV);
    let result = build(root.path(), &["--strict"]).await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    // The empty comment is no description: an informational finding.
    assert!(
        stderr.contains("info: missing-source-definition") &&
            stderr.contains("prov#Entity"),
        "{stderr}"
    );
    Ok(())
}

const UNLABELED: &str = r#"@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<https://example.org/c> a owl:Ontology ; rdfs:label "Countries"@en ;
    rdfs:comment "Countries of the world."@en .
<https://example.org/c#Country> a owl:Class ;
    rdfs:isDefinedBy <https://example.org/c> .
"#;

#[tokio::test]
async fn an_overlay_declares_the_severity_of_an_issue_code() -> Result<()> {
    let root = tempfile::tempdir()?;
    write(root.path(), "source/countries.ttl", UNLABELED);
    let plain = build(root.path(), &["--strict=warning"]).await?;
    assert!(
        plain.status.success(),
        "review findings are informational: {}",
        String::from_utf8_lossy(&plain.stderr)
    );
    write(
        root.path(),
        "source/grapharch.ttl",
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
         .\n<urn:example:overlay> a ga:SiteOverlay ;\nga:issueSeverity [ \
         ga:issueCode \"missing-source-label\" ;\nga:issueLevel ga:Warning ] \
         .\n",
    );
    let raised = build(root.path(), &["--strict=warning"]).await?;
    let stderr = String::from_utf8_lossy(&raised.stderr);
    assert!(!raised.status.success(), "{stderr}");
    assert!(
        stderr.contains("warning: missing-source-label"),
        "{stderr}"
    );
    assert!(root.path().join("output/site/index.html").is_file());
    Ok(())
}

const PREFIXES: &str = "\
    @prefix dc: <http://purl.org/dc/elements/1.1/> .\n\
    @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
    @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
    @prefix wind: <https://example.org/wind/> .\n\
    @prefix kite: <https://example.org/kite#> .\n";

const KITE: &str = "\
    <https://example.org/kite> a owl:Ontology ; rdfs:label \"Kites\"@en ;\n\
    rdfs:comment \"Kites and their makers.\"@en ;\n\
    owl:imports <https://example.org/wind/> .\n\
    dc:creator a owl:AnnotationProperty .\n\
    wind:Gust a owl:Class .\n\
    kite:Tail a owl:Class ; rdfs:isDefinedBy <https://example.org/kite> .\n\
    kite:Maker a owl:Class ; rdfs:label \"Maker\"@en ;\n\
    rdfs:comment \"Makes kites.\"@en ;\n\
    rdfs:isDefinedBy <https://example.org/kite> .\n";

const MAKERS: &str = "\
    <urn:uuid:0c0f5b0e-3f0f-4d57-9b7e-0a2f6a1f4d11> a kite:Maker .\nkite:anna \
                      a kite:Maker .\n";

const WIND: &str = "\
    <https://example.org/wind/> a owl:Ontology ; rdfs:label \"Wind\"@en \
                    ;\nrdfs:comment \"Wind.\"@en .\n";

/// Build the website of `files` and return the resources each kind of
/// missing annotation is reported for.
async fn gaps(files: &[(&str, &str)]) -> Result<[BTreeSet<String>; 2]> {
    let root = tempfile::tempdir()?;
    for (name, body) in files {
        write(
            root.path(),
            &format!("source/{name}"),
            &format!("{PREFIXES}{body}"),
        );
    }
    let result = build(root.path(), &["--verbose"]).await?;
    let report = String::from_utf8(result.stderr)?;
    assert!(result.status.success(), "{report}");
    Ok(
        ["missing-source-label", "missing-source-definition"].map(|code| {
            let start = format!("info: {code}: [");
            report
                .lines()
                .filter_map(|line| line.strip_prefix(&start))
                .filter_map(|line| line.split(']').next())
                .map(str::to_owned)
                .collect()
        }),
    )
}

fn iris(iris: &[&str]) -> BTreeSet<String> {
    iris.iter().map(|iri| (*iri).to_owned()).collect()
}

#[tokio::test]
async fn only_the_projects_own_terms_miss_an_annotation() -> Result<()> {
    let [labels, definitions] =
        gaps(&[("kite.ttl", KITE), ("makers.ttl", MAKERS)]).await?;
    // Things without a label are one issue of the page of their class.
    let (classes, labels): (BTreeSet<_>, BTreeSet<_>) = labels
        .into_iter()
        .partition(|iri| iri.starts_with("urn:grapharch:thing-class:"));
    assert_eq!(classes.len(), 1);
    assert_eq!(labels, iris(&["https://example.org/kite#Tail"]));
    assert_eq!(
        definitions,
        iris(&[
            "https://example.org/kite#Tail",
            "https://example.org/kite#anna",
        ])
    );
    Ok(())
}

#[tokio::test]
async fn a_collected_vocabulary_is_the_projects_own() -> Result<()> {
    let own = iris(&[
        "https://example.org/kite#Tail",
        "https://example.org/wind/Gust",
    ]);
    let [labels, definitions] =
        gaps(&[("kite.ttl", KITE), ("wind.ttl", WIND)]).await?;
    assert_eq!(labels, own);
    assert_eq!(definitions, own);
    Ok(())
}
