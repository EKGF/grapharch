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
    let harbour = page(&site, "data/ontologies/harbour");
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
    // A file that declares no ontology is part of the one defining its
    // terms: no sidebar entry of its own, a page beneath the ontology's.
    assert!(
        !ontologies.contains("harbour-tides"),
        "{ontologies}"
    );
    let tides = page(
        &site,
        "data/ontologies/harbour/ontology/harbour-tides.ttl",
    );
    let tides_text = texts(&tides, "main").join(" ");
    assert!(
        tides_text.contains("Part of Harbour ontology"),
        "{tides_text}"
    );
    // Terms defined by an ontology no file declares are a diagnostic.
    let canal = std::fs::read_to_string(
        site.join("data/ontologies/ontology/canal.ttl/index.html"),
    )?;
    assert!(
        canal.contains("https://example.test/canal/Lock"),
        "canal page"
    );
    assert!(
        canal.contains("which no collected file declares as an owl:Ontology"),
        "canal page lacks the undeclared-ontology warning"
    );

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
        "Classes = 3",
        "Properties = 3",
    ] {
        assert!(rows.iter().any(|r| r == row), "{row}: {rows:?}");
    }
    // The ontology groups its files: one Overview lists them all.
    let files = rows
        .iter()
        .find(|row| row.starts_with("Source files = "))
        .expect("source files row");
    assert!(
        files.contains("ontology/harbour.ttl") &&
            files.contains("ontology/harbour-tides.ttl"),
        "{files}"
    );
    let main = texts(&harbour, "main").join(" ");
    assert!(
        main.contains("Berths, vessels and their moorings."),
        "{main}"
    );

    for (data, definition) in [
        (&main, "A place where a vessel moors."),
        (
            &tides_text,
            "The rise and fall of the water at a berth.",
        ),
    ] {
        assert!(
            !data.contains(definition),
            "Data duplicates {definition}"
        );
    }
    assert_eq!(texts(&page(&site, "spec"), "main h3"), [
        "Harbour ontology",
        "Vessel ontology"
    ]);

    let family = page(&site, "spec");
    let data_links = family
        .select(&scraper::Selector::parse("main a").unwrap())
        .filter(|link| link.text().collect::<String>() == "Data page")
        .filter_map(|link| link.value().attr("href"))
        .collect::<Vec<_>>();
    assert_eq!(data_links, [
        "../data/ontologies/harbour/#overview",
        "../data/ontologies/vessel/#overview"
    ]);

    // The Data link opens the canonical standalone specification.
    let href = harbour
        .select(&scraper::Selector::parse("main a").unwrap())
        .find(|link| {
            link.text().collect::<String>() == "Read the specification"
        })
        .and_then(|link| link.value().attr("href").map(str::to_owned))
        .expect("specification link");
    let linked = site.join("data/ontologies/harbour").join(&href);
    let specification = site.join("spec/harbour");
    assert_eq!(
        std::fs::canonicalize(&linked)?,
        std::fs::canonicalize(specification.join("index.html"))?,
        "{href}"
    );
    let rendered = page(&site, "spec/harbour");
    let text = texts(&rendered, "body").join(" ");
    for expected in [
        "Harbour ontology",
        "Generated preview",
        "Berths, vessels and their moorings.",
        "ontology/harbour.ttl",
        "https://example.test/harbour/1.0/",
        "https://example.test/harbour/Berth",
        "https://example.test/harbour/atBerth",
        "https://example.test/harbour/Tide",
    ] {
        assert!(text.contains(expected), "{expected}");
    }

    // Without a declared date, the specification is dated by Git.
    let vessel = page(&site, "spec/vessel");
    assert!(
        texts(&vessel, "time").join(" ").contains("4 May 2026"),
        "{:?}",
        texts(&vessel, "time")
    );

    // An ontology without an HTTP(S) IRI states why it has no
    // specification, and the graph records the gap's code.
    let notes = page(&site, "data/ontologies/example-notes");
    let body = texts(&notes, "main").join(" ");
    assert!(
        body.contains(
            "No specification is generated: the ontology IRI is not an \
             HTTP(S) IRI"
        ),
        "{body}"
    );
    assert!(!site.join("spec/example-notes").exists());
    let graph = std::fs::read_to_string(built.output.join("documentation.nq"))?;
    assert!(graph.contains(
        "<https://ekgf.org/ontology/grapharch#specificationGap> \
         \"ontology-specification-non-http-identity\""
    ));
    Ok(())
}

/// Windows gives the main thread 1 MiB of stack; the build, including its
/// nested specification builds, must run in a debug build within that.
#[cfg(unix)]
#[tokio::test]
async fn ontology_build_runs_within_a_one_mebibyte_main_thread_stack()
-> Result<()> {
    let (root, source) = prepare("ontologies")?;
    git(&source, &["init", "--quiet"])?;
    git(&source, &["add", "."])?;
    git(&source, &[
        "commit",
        "--quiet",
        "-m",
        "Add harbour models",
    ])?;
    let result = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(
            r#"ulimit -s 1024 && exec "$0" build --offline "$1" --output "$2""#,
        )
        .arg(env!("CARGO_BIN_EXE_grapharch"))
        .arg(&source)
        .arg(root.path().join("output"))
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{:?}: {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}
