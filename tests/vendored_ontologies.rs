//! A repository's copies of well-known vocabularies are recognised against
//! the shipped known-vocabulary registry, and each decision is recorded with
//! its evidence in the exported knowledge graph.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Context, Result, ensure},
    site_fixture::{build_prepared, prepare},
    std::{path::Path, process::Command},
};

const GA: &str = "https://ekgf.org/ontology/grapharch#";
const KV: &str = "https://ekgf.org/ontology/grapharch/known-vocabulary/";

fn git(source: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.test",
        ])
        .args(args)
        .current_dir(source)
        .status()?;
    ensure!(status.success(), "git {args:?} failed");
    Ok(())
}

fn commit(source: &Path, remote: &str) -> Result<()> {
    git(source, &["init", "--quiet"])?;
    git(source, &["remote", "add", "origin", remote])?;
    git(source, &["add", "."])?;
    git(source, &[
        "commit",
        "--quiet",
        "-m",
        "Add models",
        "--date",
        "2026-05-04T10:00:00Z",
    ])
}

/// The exported knowledge graph of a build.
fn graph(output: &Path) -> Result<String> {
    let path = output.join("documentation.nq");
    std::fs::read_to_string(&path)
        .with_context(|| format!("{}", path.display()))
}

/// The provenance outcome recorded for `ontology`.
fn outcome(graph: &str, ontology: &str) -> Option<String> {
    let decision = graph.lines().find_map(|line| {
        line.contains(&format!("<{GA}provenanceOf> <{ontology}>"))
            .then(|| line.split(' ').next().unwrap().to_owned())
    })?;
    graph.lines().find_map(|line| {
        line.strip_prefix(&format!(
            "{decision} <{GA}ontologyProvenance> <{GA}"
        ))
        .map(|rest| rest.split('>').next().unwrap().to_owned())
    })
}

#[tokio::test]
async fn copies_are_vendored_or_modified_and_own_ontologies_stay_own()
-> Result<()> {
    let (root, source) = prepare("vendored")?;
    commit(&source, "https://github.com/example/harbour.git")?;
    let built = build_prepared(root, source).await?;
    let graph = graph(&built.output)?;
    assert_eq!(
        outcome(&graph, "http://www.w3.org/2004/02/skos/core").as_deref(),
        Some("VendoredCopy")
    );
    assert!(graph.contains(&format!("<{GA}matchedVersion> <{KV}skos-2009>")));
    assert_eq!(
        outcome(&graph, "http://www.w3.org/ns/org#").as_deref(),
        Some("ModifiedCopy")
    );
    assert!(
        graph.contains(&format!(
            "<{GA}addedTerm> <http://www.w3.org/ns/org#Guild>"
        )),
        "the modified copy names its added term"
    );
    assert!(graph.contains(
        "Differs from upstream Organization Ontology 0.8: adds 1 term."
    ));
    assert_eq!(
        outcome(&graph, "https://example.test/harbour/").as_deref(),
        Some("OwnOntology")
    );
    Ok(())
}

#[tokio::test]
async fn the_authoritative_repository_owns_its_vocabulary_with_zero_config()
-> Result<()> {
    let (root, source) = prepare("vendored-dprod")?;
    commit(&source, "git@github.com:EKGF/dprod.git")?;
    let built = build_prepared(root, source).await?;
    let graph = graph(&built.output)?;
    assert_eq!(
        outcome(&graph, "https://www.omg.org/spec/DPROD/dprod/").as_deref(),
        Some("AuthoritativeOntology")
    );
    assert!(graph.contains(&format!(
        "<{GA}sourceRepository> <https://github.com/EKGF/dprod>"
    )));
    Ok(())
}

#[tokio::test]
async fn the_overlay_overrides_both_ways() -> Result<()> {
    let (root, source) = prepare("vendored")?;
    std::fs::create_dir_all(source.join(".grapharch"))?;
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
         <urn:example:overlay> a ga:SiteOverlay ;\n\
         \x20   ga:authoritativeFor <http://www.w3.org/2004/02/skos/core> ;\n\
         \x20   ga:vendored <https://example.test/harbour/> ;\n\
         \x20   ga:upstreamSpec <https://example.test/harbour-spec/> .\n",
    )?;
    commit(&source, "https://github.com/example/harbour.git")?;
    let built = build_prepared(root, source).await?;
    let graph = graph(&built.output)?;
    assert_eq!(
        outcome(&graph, "http://www.w3.org/2004/02/skos/core").as_deref(),
        Some("DeclaredOwn")
    );
    assert_eq!(
        outcome(&graph, "https://example.test/harbour/").as_deref(),
        Some("DeclaredVendored")
    );
    assert!(graph.contains(&format!(
        "<{GA}upstreamSpec> <https://example.test/harbour-spec/>"
    )));
    Ok(())
}
