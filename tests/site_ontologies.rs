//! A zero-configuration build recognises the ontologies among a repository's
//! RDF files: each has a general page under Data → Ontologies, apart from
//! the Datasets, and its specification is generated in the same build
//! beneath that page, or the page states why it has none.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Result, ensure},
    site_fixture::{build_prepared, page, prepare, table, texts},
    std::{path::Path, process::Command},
};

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

async fn built() -> Result<site_fixture::Built> {
    let (root, source) = prepare("ontologies")?;
    git(&source, &["init", "--quiet"])?;
    git(&source, &["add", "."])?;
    git(&source, &[
        "commit",
        "--quiet",
        "-m",
        "Add harbour models",
        "--date",
        "2026-05-04T10:00:00Z",
    ])?;
    build_prepared(root, source).await
}

#[tokio::test]
async fn ontologies_have_pages_and_specifications_in_one_build() -> Result<()> {
    let built = built().await?;
    let site = built.site();

    // Classification: the sidebar groups the ontologies apart from the
    // datasets.
    let harbour = page(&site, "data/ontologies/ontologyharbourttl");
    let datasets = texts(&harbour, "nav[aria-label=Datasets]").join(" ");
    let ontologies = texts(&harbour, "nav[aria-label=Ontologies]").join(" ");
    assert!(
        datasets.contains("berths.ttl") && !datasets.contains("ontology"),
        "{datasets}"
    );
    for title in ["Harbour ontology", "Vessel ontology", "Harbour notes"] {
        assert!(
            ontologies.contains(title),
            "{title}: {ontologies}"
        );
    }
    assert!(!ontologies.contains("berths"), "{ontologies}");

    // The general page: what the ontology declares, and its counts.
    let rows: Vec<_> = table(&harbour)
        .into_iter()
        .map(|(cells, _)| cells.join(" = "))
        .take_while(|row| !row.starts_with("rdf:type"))
        .collect();
    for row in [
        "IRI = https://example.test/harbour/",
        "Version IRI = https://example.test/harbour/1.0/",
        "Publisher = https://example.test/port-authority",
        "License = https://creativecommons.org/licenses/by/4.0/",
        "Imports = https://example.test/vessel/",
        "Classes = 2",
        "Properties = 2",
        "Source file = ontology/harbour.ttl (distribution)",
    ] {
        assert!(rows.iter().any(|r| r == row), "{row}: {rows:?}");
    }
    let main = texts(&harbour, "main").join(" ");
    assert!(
        main.contains("Berths, vessels and their moorings."),
        "{main}"
    );

    // The specification link resolves to the specification this build
    // generated beneath the page.
    let href = harbour
        .select(&scraper::Selector::parse("main a").unwrap())
        .find(|link| {
            link.text().collect::<String>() == "Read the specification"
        })
        .and_then(|link| link.value().attr("href").map(str::to_owned))
        .expect("specification link");
    let linked = site.join("data/ontologies/ontologyharbourttl").join(&href);
    let specification =
        site.join("data/ontologies/ontologyharbourttl/specification");
    assert_eq!(
        std::fs::canonicalize(&linked)?,
        std::fs::canonicalize(specification.join("index.html"))?,
        "{href}"
    );
    let rendered = page(
        &site,
        "data/ontologies/ontologyharbourttl/specification",
    );
    let text = texts(&rendered, "body").join(" ");
    for expected in [
        "Harbour ontology",
        "Generated preview",
        "Berths, vessels and their moorings.",
        "ontology/harbour.ttl",
        "https://example.test/harbour/1.0/",
        "https://example.test/harbour/Berth",
        "https://example.test/harbour/atBerth",
    ] {
        assert!(text.contains(expected), "{expected}");
    }

    // Without a declared date, the specification is dated by Git.
    let vessel = page(
        &site,
        "data/ontologies/ontologyvesselttl/specification",
    );
    assert!(
        texts(&vessel, "time").join(" ").contains("4 May 2026"),
        "{:?}",
        texts(&vessel, "time")
    );

    // An ontology without an HTTP(S) IRI states why it has no
    // specification, and the graph records the gap's code.
    let notes = page(&site, "data/ontologies/ontologynotesttl");
    let body = texts(&notes, "main").join(" ");
    assert!(
        body.contains(
            "No specification is generated: the ontology IRI is not an \
             HTTP(S) IRI"
        ),
        "{body}"
    );
    assert!(
        !site
            .join("data/ontologies/ontologynotesttl/specification")
            .exists()
    );
    let graph = std::fs::read_to_string(built.output.join("documentation.nq"))?;
    assert!(graph.contains(
        "<https://ekgf.org/ontology/grapharch#specificationGap> \
         \"ontology-specification-non-http-identity\""
    ));
    Ok(())
}
