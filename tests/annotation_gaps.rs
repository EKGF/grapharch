//! Upstream vocabularies with annotation gaps still publish: an empty
//! literal, as W3C publishes `rdfs:comment ""@en` in PROV-O, reads as absent,
//! and a project or site overlay can declare the severity of an issue code so
//! such gaps do not trip a strict build.
use {anyhow::Result, std::path::Path, tokio::process::Command};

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
