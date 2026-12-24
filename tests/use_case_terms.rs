//! Use cases are read with the current terms of the EKGF ontologies, a term
//! they no longer have is reported with its replacement, and links to the
//! files that use cases claim lead to the pages that show them.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::{Result, ensure},
    scraper::{Html, Selector},
    site_fixture::{Built, build_prepared, page, prepare, table, texts},
    std::path::{Path, PathBuf},
    tokio::process::Command,
};

const PREFIXES: &str =
    "\
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix story: <https://ekgf.org/ontology/story#> \
     .
@prefix data-element: <https://ekgf.org/ontology/data-element#> .
@prefix \
     api: <https://ekgf.org/ontology/api#> .
@prefix annotation: <https://ekgf.org/ontology/annotation#> \
     .
@prefix sdlc: <https://ekgf.org/ontology/sdlc#> .
@prefix sbe: <https://ekgf.org/ontology/specification-by-example/> \
     .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix h: <https://harbour.example/id/> \
     .
";

/// The harbour with more `files`, built.
async fn harbour(files: &[(&str, &str)]) -> Result<Built> {
    let (root, source) = prepare("use-cases")?;
    for (path, text) in files {
        write(&source, path, &format!("{PREFIXES}{text}"));
    }
    // The fixture's own issues are warnings; only errors fail this build.
    build_prepared(root, source).await
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn issues(site: &Path) -> String {
    let html =
        std::fs::read_to_string(site.join("quality-issues.html")).unwrap();
    texts(&Html::parse_document(&html), "body").join(" ")
}

fn hrefs(html: &Html) -> Vec<(String, String)> {
    html.select(&Selector::parse("main article a").unwrap())
        .map(|link| {
            (
                link.text().collect::<String>().trim().to_owned(),
                link.value().attr("href").unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn use_cases_have_what_the_current_terms_state() -> Result<()> {
    let built = harbour(&[]).await?;
    let site = built.site();
    // Involvement and outcome relationships are stated on their own nodes.
    let personas = page(&site, "uc/use-case/customs-clearance/-/personas");
    let named: Vec<String> = table(&personas)
        .into_iter()
        .map(|(row, _)| row[0].clone())
        .collect();
    assert_eq!(named, ["Broker", "Customs officer"]);
    let outcomes = page(&site, "uc/use-case/customs-clearance/-/outcomes");
    assert!(
        texts(&outcomes, "main article")
            .join(" ")
            .contains("No vessel waits for a berth")
    );
    // A use case that owns a persona is not thereby one that involves it.
    let owned = page(&site, "uc/area/operations/-/personas");
    let (row, _) = &table(&owned)[0];
    assert_eq!(
        (row[0].as_str(), row[2].as_str(), row[3].as_str()),
        ("Stevedore", "Owned by this use case", "0")
    );
    let quality = page(&site, "uc/area/operations/-/quality");
    let involved = texts(&quality, ".ga-checks > ul > li")
        .into_iter()
        .find(|check| check.starts_with("Use cases have a persona"))
        .unwrap();
    assert!(involved.contains("Operations"), "{involved}");
    // The input is a usage of a data element, required by its own statement.
    let story = "story/planning/list-free-berths";
    let inputs = page(&site, &format!("{story}/-/inputs"));
    assert_eq!(table(&inputs)[0].0, ["Vessel name", "Required"]);
    // Whether an output is needed is not a question.
    let outputs = page(&site, &format!("{story}/-/outputs"));
    assert_eq!(texts(&outputs, "main th"), [
        "Data element",
        "Description"
    ]);
    let overview = page(&site, story);
    let text = texts(&overview, ".ga-relations")
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Provided by"), "{text}");
    assert!(text.contains("Quay office"), "{text}");
    let state = texts(&overview, ".title-state").join(" ");
    assert!(state.starts_with("Pilot"), "{state}");
    let scenarios = page(&site, &format!("{story}/-/scenarios"));
    let text = texts(&scenarios, "main article").join(" ");
    assert!(text.contains("Berth name is North 3"), "{text}");
    let issues = issues(&site);
    assert!(
        !issues.contains("use-case-retired-term"),
        "{issues}"
    );
    Ok(())
}

#[tokio::test]
async fn a_retired_term_is_reported_with_its_replacement() -> Result<()> {
    let built = harbour(&[
        (
            "operations/old/use-case.ttl",
            "h:old a uc:UseCase ; api:slug \"old\" ; rdfs:label \"Old\" ;
  uc:isPartOf h:operations ; uc:isUsedIn h:berths .
h:old-story a story:Story ; rdfs:label \"Old story\" ;
  uc:usedIn h:old ; story:hasPersona h:harbour-master ;
  sdlc:status h:pilot ; sbe:hasScenario [ a sbe:Scenario ] ;
  story:hasInput [ a story:MandatoryParameter ] .\n",
        ),
        // No use case claims this file.
        (
            "reference/old-concepts.ttl",
            "@prefix concept: <https://ekgf.org/ontology/concept#> .
h:draught a concept:DataElementConcept ;
  concept:preferredTerm h:draught-term ;
  concept:hasManifestation h:draught-column ;
  concept:usedInUseCase h:berths .\n",
        ),
    ])
    .await?;
    let site = built.site();
    let text = issues(&site);
    for (file, old, new) in [
        (
            "old/use-case.ttl",
            "use-case#isPartOf",
            "use-case#partOf",
        ),
        (
            "old/use-case.ttl",
            "use-case#isUsedIn",
            "use-case#usedIn",
        ),
        ("old/use-case.ttl", "api#slug", "annotation#slug"),
        (
            "old/use-case.ttl",
            "story#hasPersona",
            "story#playedBy",
        ),
        (
            "old/use-case.ttl",
            "sdlc#status",
            "lifecycle#inState",
        ),
        (
            "old/use-case.ttl",
            "story#hasInput",
            "story#input",
        ),
        (
            "old/use-case.ttl",
            "story#MandatoryParameter",
            "story#StoryInput with story#isMandatory true",
        ),
        (
            "old/use-case.ttl",
            "specification-by-example/hasScenario",
            "specification-by-example#hasScenario",
        ),
        (
            "reference/old-concepts.ttl",
            "concept#preferredTerm",
            "data-element#preferredBusinessTerm",
        ),
        (
            "reference/old-concepts.ttl",
            "concept#DataElementConcept",
            "data-element#DataElement",
        ),
        (
            "reference/old-concepts.ttl",
            "concept#hasManifestation",
            "data-element#manifestation",
        ),
        // The name stayed, the ontology did not.
        (
            "reference/old-concepts.ttl",
            "concept#usedInUseCase",
            "data-element#usedInUseCase",
        ),
    ] {
        let start = format!("{file} uses terms that");
        let issue = text
            .split(&start)
            .nth(1)
            .unwrap_or_else(|| panic!("{start}: {text}"));
        let stated = format!("{old} (now {new}");
        assert!(issue.contains(&stated), "{stated}: {issue}");
    }
    assert!(text.contains("use-case-retired-term"));
    // The old statements have no effect: the use case is at the top.
    let old = page(&site, "uc/use-case/old");
    assert!(
        texts(&old, "main p")
            .iter()
            .any(|text| text.starts_with("A use case at the top of the tree"))
    );
    // A story says which use case it belongs to with its own term.
    assert!(text.contains("story-without-use-case"));
    assert!(text.contains("story:partOfUseCase"));
    Ok(())
}

#[tokio::test]
async fn a_term_in_a_place_it_no_longer_has_is_reported() -> Result<()> {
    let built = harbour(&[(
        "operations/tugs/use-case.ttl",
        "@prefix lifecycle: <https://ekgf.org/ontology/lifecycle#> .
@prefix by: \
         <https://ekgf.org/ontology/specification-by-example#> .
h:tugs a uc:UseCase ; rdfs:label \"Tugs\" ; uc:partOf h:operations ;
  lifecycle:inState h:pilot .
h:book-tug a story:Story ; rdfs:label \"Book a tug\" ;
  story:partOfUseCase h:tugs ; lifecycle:hasState h:pilot ;
  story:hasImplementation h:book-tug-sparql ;
  story:input [ a story:StoryInput ;
    data-element:dataElement h:vessel-name ; story:providedBy h:move-vessel ] ;
  by:hasScenario [ a by:Scenario ; rdfs:label \"A tug is booked\" ;
    by:given [ a by:State ; by:dataset h:tugs-before ] ;
    by:then [ a by:State ; by:dataset h:tugs-after ] ] .
h:tugs-before rdfs:label \"Tugs before\" .
h:tugs-after rdfs:label \"Tugs after\" .\n",
    )])
    .await?;
    let site = built.site();
    let text = issues(&site);
    let issue = text
        .split("tugs/use-case.ttl uses terms that")
        .nth(1)
        .unwrap_or_else(|| panic!("{text}"));
    for stated in [
        "story#providedBy on an input or anything else that is not a story \
         (now story#providedBy on the story)",
        "lifecycle#inState with a state (now lifecycle#inState with a \
         lifecycle#StateTransition that has the state as its \
         lifecycle#currentState)",
        "lifecycle#hasState (now lifecycle#inState",
        "story#hasImplementation (now story#implementedBy)",
    ] {
        assert!(issue.contains(stated), "{stated}: {issue}");
    }
    // The rest of the harbour states both where they belong.
    assert_eq!(
        text.matches("uses terms that").count(),
        1,
        "{text}"
    );
    // What is stated in the wrong place has no effect.
    let story = page(&site, "story/tugs/book-a-tug");
    let shown = texts(&story, "main article").join(" ");
    for absent in ["Move a vessel", "Provided by", "Status"] {
        assert!(!shown.contains(absent), "{absent}: {shown}");
    }
    assert!(!site.join("uc/use-case/tugs/-/lifecycle").exists());
    let depends = page(&site, "uc/use-case/tugs/-/dependencies");
    assert!(!texts(&depends, "main h3").contains(&"Used by".to_owned()));
    // A state before or after the request depends on its dataset.
    let datasets = page(&site, "uc/use-case/tugs/-/datasets");
    let named: Vec<String> = table(&datasets)
        .into_iter()
        .map(|(row, _)| row[0].clone())
        .collect();
    assert_eq!(named, ["Tugs after", "Tugs before"]);
    Ok(())
}

/// Only `uc:usedIn` makes one use case depend on another.
#[tokio::test]
async fn a_provider_of_a_story_is_no_dependency() -> Result<()> {
    let built = harbour(&[(
        "operations/tugs/use-case.ttl",
        "h:tugs a uc:UseCase ; rdfs:label \"Tugs\" ; uc:partOf h:operations ;
  uc:usedIn h:berths .
h:book-tug a story:Story ; rdfs:label \"Book a tug\" ;
  story:partOfUseCase h:tugs ; story:providedBy h:move-vessel .\n",
    )])
    .await?;
    let site = built.site();
    // What `uc:usedIn` states, among the groups of the diagram.
    let named = |route: &str, group: &str| -> Vec<String> {
        let html = page(&site, route);
        texts(&html, ".ga-surroundings > ul > li")
            .into_iter()
            .find_map(|item| Some(item.strip_prefix(group)?.to_owned()))
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim().to_owned())
            .filter(|line| line.contains(char::is_alphabetic))
            .collect()
    };
    let tugs = "uc/use-case/tugs/-/dependencies";
    assert_eq!(named(tugs, "Used by"), ["Berth management"]);
    assert!(named(tugs, "Uses").is_empty());
    let berths = "uc/area/berths/-/dependencies";
    assert_eq!(named(berths, "Uses"), ["Tugs"]);
    assert_eq!(named(berths, "Used by"), ["Customs Clearance"]);
    let story = page(&site, "story/tugs/book-a-tug");
    let shown = texts(&story, ".ga-relations li a");
    assert!(
        shown.contains(&"Move a vessel".to_owned()),
        "{shown:?}"
    );
    Ok(())
}

const SITE: &str = "\
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix \
                    dct: <http://purl.org/dc/terms/> .
<urn:p> a ga:Project ; dct:title \
                    \"Harbour\" ; ga:contentSource \"docs\" ;
  ga:repository <https://github.com/example/harbour> \
                    ;
  ga:scope <urn:s> ; ga:target <urn:t> .
<urn:t> a ga:Target ; ga:renderer ga:WebsiteRenderer ; ga:destination \"site\" \
                    ;
  ga:scope <urn:s> ; ga:profile <urn:f> .
<urn:s> a ga:Scope . <urn:f> a ga:Profile .
";

/// A configured website in a Git checkout whose pages are in `docs`.
fn checkout(home: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    write(&source, "site.ttl", SITE);
    write(&source, "docs/index.md", home);
    write(&source, "docs/crane.step", "crane\n");
    write(
        &source,
        "docs/tree/index.ttl",
        &format!(
            "{PREFIXES}h:harbour a uc:UseCase ; rdfs:label \"Harbour\" ;
  uc:hasStereoType uc:UseCaseStereoTypeUseCase .\n"
        ),
    );
    write(
        &source,
        "docs/tree/index.md",
        "# The harbour\n\nIts plan.\n\n## Tide plan\n\nHigh water first.\n",
    );
    write(
        &source,
        "docs/tree/moor/index.ttl",
        &format!(
            "{PREFIXES}@prefix by: \
             <https://ekgf.org/ontology/specification-by-example#> .
h:moor a story:Story ; rdfs:label \"Moor\" ;
  story:partOfUseCase h:harbour ; by:hasScenario [ a by:Scenario ;
    rdfs:label \"At high water\" ; by:given [ by:dataset h:tides ] ] .\n"
        ),
    );
    write(
        &source,
        "docs/tree/tides.ttl",
        &format!(
            "{PREFIXES}@prefix dcat: <http://www.w3.org/ns/dcat#> .
h:tides a dcat:Dataset ; rdfs:label \"Tides\" .\n"
        ),
    );
    write(
        &source,
        "docs/tree/moor/index.md",
        "# Mooring\n\nHow it is done.\n",
    );
    for args in [
        &["init", "-q"][..],
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/example/harbour.git",
        ],
        &["add", "."],
        &[
            "-c",
            "user.name=Example",
            "-c",
            "user.email=example@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "harbour",
        ],
    ] {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(&source)
            .status()?;
        ensure!(status.success(), "git {args:?}");
    }
    Ok((root, source))
}

/// Build the configured website as its CI does.
async fn configured(source: &Path) -> Result<(std::process::Output, PathBuf)> {
    let output = source.with_file_name("output");
    let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
        .args(["publication", "build-site", "--strict", "--offline"])
        .args(["--project", "urn:p", "--target", "urn:t", "--source"])
        .arg(source)
        .arg("--definitions")
        .arg(source.join("site.ttl"))
        .arg("--output-root")
        .arg(&output)
        .output()
        .await?;
    Ok((result, output.join("site")))
}

/// The route of the one use case: its stereotype is not collected, so the
/// route spells the name in its IRI.
const HARBOUR: &str = "uc/use-case-stereo-type-use-case/harbour/";

#[tokio::test]
async fn a_link_to_a_claimed_file_leads_to_the_page_that_shows_it() -> Result<()>
{
    let (_root, source) = checkout(
        "# Home\n\n[The harbour](tree/index.md), [its \
         plan](tree/index.md#tide-plan), [mooring](./tree/moor/index.md) and \
         [a crane](crane.step).\n",
    )?;
    let (result, site) = configured(&source).await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    let links = hrefs(&page(&site, ""));
    let to = |label: &str| {
        links
            .iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("{label}: {links:?}"))
            .1
            .as_str()
    };
    assert_eq!(to("The harbour"), HARBOUR);
    assert_eq!(to("its plan"), format!("{HARBOUR}#tide-plan"));
    assert_eq!(to("mooring"), "story/harbour/moor/");
    let crane = to("a crane");
    assert!(crane.ends_with("/docs/crane.step"), "{crane}");
    let harbour = page(&site, HARBOUR);
    assert!(
        harbour
            .select(&Selector::parse("#tide-plan").unwrap())
            .next()
            .is_some()
    );
    // The files a use case page lists are links into the documentation
    // directory of the repository.
    let ownership = page(&site, &format!("{HARBOUR}-/ownership"));
    assert!(
        hrefs(&ownership).iter().any(|(_, href)| {
            href.starts_with("https://github.com/example/harbour/blob/") &&
                href.ends_with("/docs/tree/index.ttl")
        }),
        "{:?}",
        hrefs(&ownership)
    );
    // A dataset is its file.
    for route in [
        "story/harbour/moor/-/scenarios".to_owned(),
        format!("{HARBOUR}-/datasets"),
    ] {
        let links = hrefs(&page(&site, &route));
        assert!(
            links.iter().any(|(text, href)| {
                text == "Tides" && href.ends_with("/docs/tree/tides.ttl")
            }),
            "{route}: {links:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_link_to_no_part_of_a_claimed_file_fails_a_strict_build() -> Result<()>
{
    let (_root, source) = checkout(
        "# Home\n\n[Its cranes](tree/index.md#cranes) and [the \
         quay](tree/quay.md).\n",
    )?;
    let (result, site) = configured(&source).await?;
    assert!(!result.status.success(), "a strict build passed");
    let text = issues(&site);
    assert!(text.contains("tree/index.md#cranes"), "{text}");
    assert!(text.contains("tree/quay.md"), "{text}");
    assert!(hrefs(&page(&site, "")).is_empty());
    Ok(())
}

#[tokio::test]
async fn a_stereotype_nobody_defines_is_reported_once() -> Result<()> {
    let built = harbour(&[(
        "operations/pier/use-case.ttl",
        "h:pier a uc:UseCase ; rdfs:label \"Pier\" ; uc:hasStereoType \
         h:LoadingArea .
h:jetty a uc:UseCase ; rdfs:label \"Jetty\" ; uc:hasStereoType h:LoadingArea \
         .\n",
    )])
    .await?;
    let site = built.site();
    assert!(site.join("uc/loading-area/pier/index.html").exists());
    let text = issues(&site);
    let stated = "2 use cases have the stereotype \
                  https://harbour.example/id/LoadingArea, which no collected \
                  file describes";
    assert_eq!(text.matches(stated).count(), 1, "{text}");
    Ok(())
}

/// The catalog's home page is the one address of it that never moves.
#[tokio::test]
async fn the_ekgf_theme_links_to_the_home_page_of_the_catalog() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    let theme = "https://ekgf.org/ontology/grapharch/theme/ekgf#";
    write(
        &source,
        "site.ttl",
        &SITE.replace(
            "a ga:Profile .",
            &format!(
                "a ga:Profile ; ga:theme ga:EkgfTheme ;
  ga:siteFooter <{theme}documentation-footer> ;
  ga:umbrella <{theme}umbrella> ."
            ),
        ),
    );
    write(&source, "docs/index.md", "# Home\n\nA page.\n");
    let (result, site) = configured(&source).await?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{stderr}");
    let home = page(&site, "");
    let catalog: Vec<&str> = home
        .select(&Selector::parse("a").unwrap())
        .filter(|link| {
            link.text()
                .collect::<String>()
                .trim()
                .starts_with("Catalog")
        })
        .filter_map(|link| link.value().attr("href"))
        .collect();
    assert!(!catalog.is_empty());
    assert!(
        catalog
            .iter()
            .all(|href| *href == "https://ekgf.org/catalog/"),
        "{catalog:?}"
    );
    Ok(())
}
