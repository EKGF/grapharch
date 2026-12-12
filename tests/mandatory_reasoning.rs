//! Reason is a mandatory build stage: `grapharch build` infers the RDFS
//! subclass closure after collection, without a separate reason command, so
//! the documentation graph carries the inferred generalizations.
use {
    anyhow::{Result, ensure},
    std::path::Path,
    tokio::process::Command,
};

const ONTOLOGY: &str = r#"
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<https://example.org/zoo> a owl:Ontology ; rdfs:label "Zoo" .
<https://example.org/zoo#Puppy> a owl:Class ; rdfs:label "Puppy" ;
    rdfs:isDefinedBy <https://example.org/zoo> ;
    rdfs:subClassOf <https://example.org/zoo#Dog> .
<https://example.org/zoo#Dog> a owl:Class ; rdfs:label "Dog" ;
    rdfs:isDefinedBy <https://example.org/zoo> ;
    rdfs:subClassOf <https://example.org/zoo#Animal> .
<https://example.org/zoo#Animal> a owl:Class ; rdfs:label "Animal" ;
    rdfs:isDefinedBy <https://example.org/zoo> .
"#;

/// Whether an N-Quads line states `subject predicate object` in any graph.
fn states(graph: &str, subject: &str, predicate: &str, object: &str) -> bool {
    let prefix = format!("<{subject}> <{predicate}> <{object}> ");
    graph.lines().any(|line| line.starts_with(&prefix))
}

async fn build(root: &Path) -> Result<String> {
    let source = root.join("source");
    std::fs::create_dir_all(&source)?;
    std::fs::write(source.join("zoo.ttl"), ONTOLOGY)?;
    let output = root.join("output");
    let built = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .arg("build")
        .arg(&source)
        .arg("--output")
        .arg(&output)
        .arg("--offline")
        .output()
        .await?;
    ensure!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Ok(std::fs::read_to_string(
        output.join("documentation.nq"),
    )?)
}

#[tokio::test]
async fn build_infers_subclass_generalizations_without_a_reason_command()
-> Result<()> {
    let directory = tempfile::tempdir()?;
    let graph = build(directory.path()).await?;
    let sub = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
    ensure!(
        states(
            &graph,
            "https://example.org/zoo#Puppy",
            sub,
            "https://example.org/zoo#Animal"
        ),
        "the build did not infer Puppy as a subclass of Animal"
    );
    ensure!(
        graph.contains("urn:grapharch:reason:rdfs-subclass"),
        "the documentation graph does not retain the Reason contribution"
    );
    Ok(())
}
