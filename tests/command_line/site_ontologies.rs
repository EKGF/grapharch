//! A zero-configuration build recognises the ontologies among a repository's
//! RDF files: each has a general page under Data → Ontologies, apart from
//! the Datasets, and its specification is generated in the same build
//! beneath that page, or the page states why it has none. An ontology with
//! a specification is listed in Specs and not in the Data sidebar.
use {
    crate::site_fixture,
    anyhow::{Result, ensure},
    site_fixture::{build_prepared, page, prepare, texts},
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
    // An ontology with a specification is listed in Specs, not here; one
    // without a specification is listed here.
    assert!(
        ontologies.contains("Harbour notes"),
        "{ontologies}"
    );
    for title in ["Harbour ontology", "Vessel ontology"] {
        assert!(
            !ontologies.contains(title),
            "{title} has a specification: {ontologies}"
        );
    }
    // The landing page counts the ontologies that Data lists.
    let listed: Vec<_> = site_fixture::overview(&page(&site, "data"))
        .into_iter()
        .filter(|(section, ..)| section == "Ontologies")
        .map(|(_, count, _)| count)
        .collect();
    assert!(
        !listed.is_empty() &&
            listed[0].parse::<usize>()? <
                ["harbour", "vessel", "canal", "notes"].len(),
        "{listed:?}"
    );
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

    let overview = texts(&harbour, "main").join(" ");
    for count in ["3 classes", "3 properties"] {
        assert!(overview.contains(count), "{overview}");
    }
    for detail in [
        "Version IRI",
        "Publisher",
        "Imports",
        "Source files",
        "Distribution",
        "RDF content",
    ] {
        assert!(!overview.contains(detail), "{overview}");
    }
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
    assert_eq!(
        texts(&page(&site, "spec"), "main .ontology-card h2"),
        ["Harbour ontology", "Vessel ontology"]
    );

    let family = page(&site, "spec");
    assert_eq!(texts(&family, "main h1"), ["Specs"]);
    let harbour_card =
        ".ontology-card[data-class-count='3'][data-property-count='3']";
    assert_eq!(texts(&family, &format!("{harbour_card} p")), [
        "Berths, vessels and their moorings."
    ]);
    let links = family
        .select(&scraper::Selector::parse("main .ontology-card-link").unwrap())
        .filter_map(|link| link.value().attr("href"))
        .collect::<Vec<_>>();
    assert_eq!(links, [
        "../spec/harbour/index.html",
        "../spec/vessel/index.html"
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

/// Ontologies such as those of the OMG do not say of each term which
/// ontology defines it: the addresses of the terms show it.
#[tokio::test]
async fn ontologies_whose_terms_name_no_definer_are_a_family_of_specifications()
-> Result<()> {
    let (root, source) = prepare("ontologies")?;
    std::fs::remove_dir_all(source.join("ontology"))?;
    std::fs::create_dir(source.join("ontology"))?;
    for (name, title, term) in
        [("cranes", "Cranes", "Crane"), ("quays", "Quays", "Quay")]
    {
        std::fs::write(
            source.join(format!("ontology/{name}.ttl")),
            format!(
                "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix \
                 rdfs: <http://www.w3.org/2000/01/rdf-schema#> \
                 .\n<https://example.test/{name}/> a owl:Ontology ; \
                 rdfs:label \"{title}\"@en ; \
                 <http://purl.org/dc/terms/abstract> \"About \
                 {title}.\"@en .\n<https://example.test/{name}/{term}> a \
                 owl:Class ; rdfs:label \"{term}\"@en .\n"
            ),
        )?;
    }
    git(&source, &["init", "--quiet"])?;
    git(&source, &["add", "."])?;
    git(&source, &[
        "commit",
        "--quiet",
        "-m",
        "Add models",
    ])?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let tabs = texts(
        &page(&site, "data/ontologies"),
        "header .repository-tabs a, header .primary-navigation a",
    );
    assert!(tabs.iter().any(|tab| tab == "Specs"), "{tabs:?}");
    let cards = texts(&page(&site, "spec"), "main").join(" ");
    for card in ["Cranes", "Quays", "About Cranes.", "About Quays."] {
        assert!(cards.contains(card), "{card}: {cards}");
    }
    for (name, term) in [("cranes", "Crane"), ("quays", "Quay")] {
        let specification =
            texts(&page(&site, &format!("spec/{name}")), "main");
        let text = specification.join(" ");
        assert!(text.contains(term), "{name}");
        assert!(
            !text.contains("declares no English"),
            "{name}: {text}"
        );
    }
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
