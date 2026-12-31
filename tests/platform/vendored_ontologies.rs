//! A repository's copies of well-known vocabularies are recognised against
//! the shipped known-vocabulary registry, and each decision is recorded with
//! its evidence in the exported knowledge graph.
use {
    crate::site_fixture,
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

/// The registry no longer lists the Story Service Ontology, which its
/// publisher removed. A repository that still has a copy builds, and the
/// copy counts as its own.
#[tokio::test]
async fn a_copy_of_a_removed_vocabulary_is_an_ontology_of_the_project()
-> Result<()> {
    let built = site_fixture::build_in_place("retired-vocabulary").await?;
    assert_eq!(
        outcome(
            &graph(&built.output)?,
            "https://ekgf.org/ontology/story-service#"
        )
        .as_deref(),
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

#[tokio::test]
async fn vendored_copies_are_listed_apart_and_link_their_official_specification()
-> Result<()> {
    let (root, source) = prepare("vendored")?;
    commit(&source, "https://github.com/example/harbour.git")?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let skos = site_fixture::page(&site, &route_of(&site, "SKOS Vocabulary"));
    let vendored =
        site_fixture::texts(&skos, "nav[aria-label='Vendored ontologies']")
            .join(" ");
    let own =
        site_fixture::texts(&skos, "nav[aria-label=Ontologies]").join(" ");
    assert!(vendored.contains("SKOS"), "{vendored}");
    assert!(!own.contains("SKOS"), "{own}");
    // The project's own ontology has a specification: Specs lists it.
    assert!(!own.contains("Harbour ontology"), "{own}");
    let main = site_fixture::texts(&skos, "main").join(" ");
    assert!(main.contains("External"), "{main}");
    assert!(
        main.contains("Identical to SKOS 2009-08-18"),
        "{main}"
    );
    assert!(
        main.contains("read its official specification."),
        "a link shows its text only: {main}"
    );
    assert!(!main.contains("Licence: <"), "{main}");
    let links: Vec<String> = skos
        .select(&scraper::Selector::parse("main a").unwrap())
        .filter_map(|a| a.value().attr("href").map(str::to_owned))
        .collect();
    assert!(
        links
            .iter()
            .any(|href| href == "https://www.w3.org/TR/skos-reference/"),
        "{links:?}"
    );
    // No generated specification, PDF or Specs entry for the copy.
    assert!(
        !site
            .join(route_of(&site, "SKOS Vocabulary"))
            .join("specification")
            .exists()
    );
    let specs = std::fs::read_to_string(site.join("spec/index.html"))
        .unwrap_or_default();
    assert!(
        !specs.contains("SKOS"),
        "Specs lists the vendored copy"
    );
    // The index lists publisher, version and licence.
    let index = site_fixture::texts(
        &site_fixture::page(&site, "data/vendored-ontologies"),
        "main",
    )
    .join(" ");
    for expected in
        ["World Wide Web Consortium (W3C)", "2009-08-18", "External"]
    {
        assert!(index.contains(expected), "{expected}: {index}");
    }
    for markup in ["](", "<http"] {
        assert!(
            !index.contains(markup),
            "Markdown as text: {index}"
        );
    }
    // The modified copy is the project's own, with its specification.
    let mut specified = false;
    for entry in std::fs::read_dir(site.join("spec"))? {
        let page = entry?.path().join("index.html");
        specified |= page.is_file() &&
            std::fs::read_to_string(page)?
                .contains("Core organization ontology");
    }
    assert!(specified, "no specification of the modified copy");
    Ok(())
}

#[tokio::test]
async fn terms_of_a_vendored_vocabulary_link_to_its_official_anchors()
-> Result<()> {
    let (root, source) = prepare("vendored")?;
    std::fs::write(
        source.join("ontology/glossary.ttl"),
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
         <https://example.test/glossary/> a owl:Ontology ; rdfs:label \"Glossary\"@en .\n\
         <https://example.test/glossary/Term> a owl:Class ; rdfs:label \"term\"@en ;\n\
         \x20   rdfs:subClassOf skos:Concept ;\n\
         \x20   rdfs:isDefinedBy <https://example.test/glossary/> .\n",
    )?;
    commit(&source, "https://github.com/example/harbour.git")?;
    let built = build_prepared(root, source).await?;
    let page = site_fixture::page(&built.site(), "spec/glossary");
    let links: Vec<String> = page
        .select(&scraper::Selector::parse("main a").unwrap())
        .filter_map(|a| a.value().attr("href").map(str::to_owned))
        .collect();
    assert!(
        links.iter().any(|href| {
            href == "https://www.w3.org/TR/skos-reference/#Concept"
        }),
        "{links:?}"
    );
    Ok(())
}

/// The overlay that republishes vendored ontologies.
fn publish_overlay(source: &Path) -> Result<()> {
    std::fs::create_dir_all(source.join(".grapharch"))?;
    std::fs::write(
        source.join(".grapharch/project.ttl"),
        "@prefix ga: <https://ekgf.org/ontology/grapharch#> \
         .\n<urn:example:overlay> a ga:SiteOverlay ;\n\x20   \
         ga:vendoredOntologies ga:Publish .\n",
    )?;
    Ok(())
}

#[tokio::test]
async fn publish_mode_republishes_vendored_copies_with_spec_and_pdf()
-> Result<()> {
    let (root, source) = prepare("vendored")?;
    std::fs::write(
        source.join("ontology/glossary.ttl"),
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         @prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n\
         <https://example.test/glossary/> a owl:Ontology ; rdfs:label \"Glossary\"@en .\n\
         <https://example.test/glossary/Term> a owl:Class ; rdfs:label \"term\"@en ;\n\
         \x20   rdfs:subClassOf skos:Concept ;\n\
         \x20   rdfs:isDefinedBy <https://example.test/glossary/> .\n",
    )?;
    publish_overlay(&source)?;
    commit(&source, "https://github.com/example/harbour.git")?;
    let built = build_prepared(root, source).await?;
    let site = built.site();
    let skos_route = route_of(&site, "SKOS Vocabulary");
    let skos = site_fixture::page(&site, &skos_route);
    // Still listed under Vendored ontologies, not as the project's own.
    let vendored =
        site_fixture::texts(&skos, "nav[aria-label='Vendored ontologies']")
            .join(" ");
    let own =
        site_fixture::texts(&skos, "nav[aria-label=Ontologies]").join(" ");
    assert!(vendored.contains("SKOS"), "{vendored}");
    assert!(!own.contains("SKOS"), "{own}");
    // The specification and its PDF are published at the stable routes.
    let spec = site.join("spec/skos/index.html");
    assert!(spec.is_file(), "no republished specification");
    assert!(
        site.join("pdf/skos.pdf").is_file(),
        "no republished PDF"
    );
    let spec_text =
        site_fixture::texts(&site_fixture::page(&site, "spec/skos"), "main")
            .join(" ");
    assert!(
        spec_text.contains(
            "Republished from World Wide Web Consortium (W3C), source: \
             https://www.w3.org/TR/skos-reference/, licence: "
        ),
        "{spec_text}"
    );
    // The Data entry links to the republished specification.
    let links = |page: &scraper::Html| -> Vec<String> {
        page.select(&scraper::Selector::parse("main a").unwrap())
            .filter_map(|a| a.value().attr("href").map(str::to_owned))
            .collect()
    };
    let skos_links = links(&skos);
    assert!(
        skos_links.iter().any(|href| href.contains("spec/skos/")),
        "{skos_links:?}"
    );
    // The republished copy's terms link locally, not to the official spec.
    let glossary = site_fixture::page(&site, "spec/glossary");
    let glossary_links = links(&glossary);
    assert!(
        site_fixture::page(&site, "spec/skos")
            .select(&scraper::Selector::parse("[id='term:Concept']").unwrap())
            .next()
            .is_some()
    );
    assert!(
        !glossary_links.iter().any(|href| {
            href == "https://www.w3.org/TR/skos-reference/#Concept"
        }),
        "{glossary_links:?}"
    );
    assert!(
        glossary_links
            .iter()
            .any(|href| { href == "../skos/index.html#term:Concept" }),
        "{glossary_links:?}"
    );
    Ok(())
}

/// The route of the Data page the sidebar labels `title`, as the stable route
/// scheme chose it.
fn route_of(site: &Path, title: &str) -> String {
    let index = site_fixture::page(site, "data");
    let href = index
        .select(&scraper::Selector::parse("a").unwrap())
        .find(|a| a.text().collect::<String>().trim() == title)
        .and_then(|a| a.value().attr("href"))
        .unwrap_or_else(|| panic!("no sidebar entry {title}"))
        .to_owned();
    href.trim_start_matches("../")
        .trim_end_matches('/')
        .to_owned()
}
