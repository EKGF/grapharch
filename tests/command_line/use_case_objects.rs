//! Stories, outcomes, personas and data elements have pages of their own,
//! laid out like the page of a use case, and everything that names one
//! links to it.
use {
    crate::site_fixture,
    anyhow::Result,
    scraper::{Html, Selector},
    site_fixture::{Built, build_prepared, page, prepare, table, texts},
    std::path::{Path, PathBuf},
};

const PREFIXES: &str =
    "\
@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix story: <https://ekgf.org/ontology/story#> \
     .
@prefix data-element: <https://ekgf.org/ontology/data-element#> .
@prefix \
     outcome: <https://ekgf.org/ontology/outcome#> .
@prefix persona: <https://ekgf.org/ontology/persona#> \
     .
@prefix annotation: <https://ekgf.org/ontology/annotation#> .
@prefix rdfs: \
     <http://www.w3.org/2000/01/rdf-schema#> .
@prefix h: <https://harbour.example/id/> \
     .
";

async fn harbour(files: &[(&str, &str)]) -> Result<Built> {
    let (root, source) = prepare("use-cases")?;
    for (path, text) in files {
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, format!("{PREFIXES}{text}"))?;
    }
    build_prepared(root, source).await
}

fn rail(html: &Html) -> Vec<String> { texts(html, ".page-rail li") }

/// The breadcrumb after the icon of the home page.
fn trail(html: &Html) -> Vec<String> {
    texts(
        html,
        ".breadcrumbs a, .breadcrumbs > span:not([aria-hidden])",
    )
    .into_iter()
    .filter(|step| !step.is_empty())
    .collect()
}

/// The website path each link of the content leads to, with its text.
fn links(html: &Html, route: &str) -> Vec<(String, String)> {
    let base =
        url::Url::parse(&format!("https://harbour.example/{route}/")).unwrap();
    html.select(&Selector::parse("main article a").unwrap())
        .filter_map(|link| {
            let target = base.join(link.value().attr("href")?).ok()?;
            Some((
                link.text().collect::<String>().trim().to_owned(),
                target.path().trim_matches('/').to_owned(),
            ))
        })
        .collect()
}

fn issues(site: &Path) -> String {
    let html =
        std::fs::read_to_string(site.join("quality-issues.html")).unwrap();
    texts(&Html::parse_document(&html), "body").join(" ")
}

fn pages(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            pages(&path, found);
        } else if path.file_name().is_some_and(|name| name == "index.html") {
            found.push(path);
        }
    }
}

#[tokio::test]
async fn everything_around_a_use_case_has_a_page_with_a_rail() -> Result<()> {
    let built = harbour(&[]).await?;
    let site = built.site();

    let outcome = page(&site, "outcome/no-vessel-waits-for-a-berth");
    assert_eq!(texts(&outcome, "h1"), [
        "No vessel waits for a berth"
    ]);
    assert_eq!(texts(&outcome, "h1 + .title-badge"), ["Outcome"]);
    assert_eq!(rail(&outcome), [
        "Overview",
        "Use Cases 3",
        "Stories 1",
        "Personas 1",
        "Data Elements 2",
    ]);
    // Several use cases share it, so it is in the tree of none.
    assert_eq!(trail(&outcome), [
        "Use cases",
        "No vessel waits for a berth"
    ]);

    let persona = page(&site, "persona/harbour-master");
    assert_eq!(texts(&persona, "h1 + .title-badge"), ["Persona"]);
    assert_eq!(rail(&persona), [
        "Overview",
        "Use Cases 1",
        "Stories 1",
        "Outcomes 1",
        "Data Elements 2",
    ]);
    assert!(
        texts(&persona, "main p")
            .contains(&"Decides where each vessel lies.".to_owned())
    );
    assert_eq!(
        texts(&persona, ".repository-sidebar a[aria-current]"),
        ["Berth planning Service · 1"]
    );
    // The use case that owns a persona, not one that involves it.
    let owned = page(&site, "persona/stevedore");
    assert_eq!(trail(&owned), [
        "Use cases",
        "Operations",
        "Stevedore"
    ]);

    let element = page(&site, "data-element/vessel-name");
    assert_eq!(texts(&element, "h1 + .title-badge"), [
        "Data Element"
    ]);
    assert_eq!(rail(&element), [
        "Overview",
        "Use Cases 1",
        "Stories 1",
        "Data Element Sets 0",
        "Manifestations 1",
        "Sightings 0",
    ]);
    assert_eq!(trail(&element), [
        "Data",
        "Data Elements",
        "Vessel name"
    ]);

    // Every part has an address beneath that of its thing.
    for (route, heading, listed) in [
        (
            "outcome/no-vessel-waits-for-a-berth/-/stories",
            "Stories",
            "List the free berths",
        ),
        (
            "persona/harbour-master/-/outcomes",
            "Outcomes",
            "No vessel waits for a berth",
        ),
        (
            "data-element/vessel-name/-/stories",
            "Stories",
            "List the free berths",
        ),
        (
            "story/planning/list-free-berths/-/personas",
            "Personas",
            "Harbour master",
        ),
    ] {
        let part = page(&site, route);
        assert_eq!(texts(&part, "main h2")[0], heading, "{route}");
        assert_eq!(table(&part)[0].0[0], listed, "{route}");
        assert_eq!(trail(&part).last().unwrap(), heading, "{route}");
        assert_eq!(
            texts(&part, ".page-rail a[aria-current=page]").len(),
            1,
            "{route}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_name_is_a_link_to_its_page_wherever_it_is() -> Result<()> {
    let built = harbour(&[]).await?;
    let site = built.site();
    let to = [
        (
            "List the free berths",
            "story/planning/list-free-berths",
        ),
        (
            "No vessel waits for a berth",
            "outcome/no-vessel-waits-for-a-berth",
        ),
        ("Harbour master", "persona/harbour-master"),
        ("Vessel name", "data-element/vessel-name"),
        ("Berth name", "data-element/berth-name"),
        ("Berth planning", "uc/service/planning"),
    ];
    let names = |route: &str, named: &[usize]| {
        let links = links(&page(&site, route), route);
        for index in named {
            let (text, target) = to[*index];
            assert!(
                links.iter().any(|(t, l)| t == text && l == target),
                "{route}: {text} -> {target}: {links:?}"
            );
        }
    };
    names("uc/service/planning/-/outcomes", &[0, 1]);
    names("uc/service/planning/-/personas", &[0, 2]);
    names("uc/service/planning/-/stories", &[0, 1, 2]);
    names("uc/service/planning/-/data-elements", &[0, 3, 4]);
    names("story/planning/list-free-berths", &[1, 2, 5]);
    names("story/planning/list-free-berths/-/inputs", &[3]);
    names("story/planning/list-free-berths/-/scenarios", &[
        3, 4,
    ]);
    names(
        "outcome/no-vessel-waits-for-a-berth/-/use-cases",
        &[5],
    );
    names("persona/harbour-master/-/data-elements", &[3, 4]);
    names("data-element/vessel-name", &[0, 5]);
    names("data/elements", &[3, 4]);
    // One table, not one for each outcome.
    let outcomes = page(&site, "uc/service/planning/-/outcomes");
    assert_eq!(texts(&outcomes, "main table").len(), 1);

    // No link of any page leads nowhere.
    let mut files = Vec::new();
    pages(&site, &mut files);
    for file in files {
        let html = Html::parse_document(&std::fs::read_to_string(&file)?);
        for link in html.select(&Selector::parse("a[href]").unwrap()) {
            let href = link.value().attr("href").unwrap();
            let path = href.split(['#', '?']).next().unwrap();
            if path.is_empty() || href.contains(':') {
                continue;
            }
            let target = file.parent().unwrap().join(path);
            assert!(
                target.is_file() || target.join("index.html").is_file(),
                "{}: {href}",
                file.display()
            );
        }
    }
    Ok(())
}

const OUTCOMES: &str = "
h:goal a outcome:OutcomeStereoType ; rdfs:label \"Goal\" .
h:done a outcome:OutcomeStereoType ;
  annotation:slug \"definition-of-done\" ; rdfs:label \"Done\" .
h:plain a outcome:OutcomeStereoType ; rdfs:label \"Outcome\" .
";

#[tokio::test]
async fn an_outcome_is_beneath_its_stereotype() -> Result<()> {
    let built = harbour(&[
        // A file of stereotypes counts wherever it is.
        ("reference/kinds.ttl", OUTCOMES),
        (
            "operations/tugs/use-case.ttl",
            "ekgid:tugs a uc:UseCase ; rdfs:label \"Tugs\" ;
  uc:partOf ekgid:operations ;
  outcome:hasOutcome ekgid:t1 , ekgid:t2 , ekgid:t3 , ekgid:t4 , ekgid:t5 , \
             ekgid:cheaper-tugs .
ekgid:t1 a outcome:Outcome ; rdfs:label \"Quick\" ; outcome:stereotype h:goal .
ekgid:t2 a outcome:Outcome ; rdfs:label \"Tested\" ; outcome:stereotype h:done \
             .
ekgid:t3 a outcome:Outcome ; rdfs:label \"Calm\" ; outcome:stereotype h:plain .
ekgid:t4 a outcome:Outcome ; rdfs:label \"Goal\" .
ekgid:t5 a outcome:Outcome ; rdfs:label \"Dry\" ; outcome:stereotype \
             h:KeyResult .
ekgid:cheaper-tugs a outcome:Outcome ; rdfs:label \"Cheaper\" .
",
        ),
        (
            "operations/pier/use-case.ttl",
            "ekgid:pier a uc:UseCase ; rdfs:label \"Pier\" ;
  uc:partOf ekgid:operations ; outcome:hasOutcome ekgid:cheaper-pier .
ekgid:cheaper-pier a outcome:Outcome ; rdfs:label \"Cheaper\" .
",
        ),
    ])
    .await?;
    let site = built.site();
    for (route, title, badge) in [
        ("goal/quick", "Quick", "Goal"),
        ("definition-of-done/tested", "Tested", "Done"),
        // Never `/outcome/outcome/`.
        ("calm", "Calm", "Outcome"),
        // Its name is that of a stereotype, whose outcomes stay beneath it.
        ("goal", "Goal", "Outcome"),
        ("key-result/dry", "Dry", "KeyResult"),
        // Both have their use case in the name, whichever comes first.
        ("tugs-cheaper", "Cheaper", "Outcome"),
        ("pier-cheaper", "Cheaper", "Outcome"),
    ] {
        let outcome = page(&site, &format!("outcome/{route}"));
        assert_eq!(texts(&outcome, "h1"), [title], "{route}");
        assert_eq!(
            texts(&outcome, "h1 + .title-badge"),
            [badge],
            "{route}"
        );
    }
    assert!(!site.join("outcome/outcome").exists());
    assert!(!site.join("outcome/cheaper").exists());
    // A stereotype has no page of its own, and neither does `goal/-/`
    // belong to it.
    assert!(!site.join("outcome/definition-of-done/index.html").exists());
    assert_eq!(trail(&page(&site, "outcome/goal/-/use-cases")), [
        "Use cases",
        "Operations",
        "Tugs",
        "Goal",
        "Use Cases"
    ]);
    // A list says what kind each is, when one of them does.
    let listed = page(&site, "uc/use-case/tugs/-/outcomes");
    assert_eq!(texts(&listed, "main th"), [
        "Outcome",
        "How far",
        "Stereotype",
        "Stated by",
        "Stories",
        "Personas",
        "Data elements"
    ]);
    let listed = page(&site, "uc/use-case/pier/-/outcomes");
    assert_eq!(texts(&listed, "main th").len(), 6);
    let text = issues(&site);
    assert!(
        text.contains(
            "1 outcome has the stereotype \
             https://harbour.example/id/KeyResult, which no collected file \
             describes"
        ),
        "{text}"
    );
    // The fixture's use cases have the only collision that is reported.
    assert_eq!(
        text.matches("Cheaper").count(),
        0,
        "ordinary clashes are no issue: {text}"
    );
    Ok(())
}

#[tokio::test]
async fn an_address_two_outcomes_of_one_use_case_want_is_reported() -> Result<()>
{
    let built = harbour(&[(
        "operations/tugs/use-case.ttl",
        "ekgid:tugs a uc:UseCase ; rdfs:label \"Tugs\" ;
  outcome:hasOutcome ekgid:t1 , ekgid:t2 .
ekgid:t1 a outcome:Outcome ; rdfs:label \"Quick\" .
ekgid:t2 a outcome:Outcome ; rdfs:label \"Quick\" .
",
    )])
    .await?;
    let site = built.site();
    assert!(site.join("outcome/tugs-quick/index.html").exists());
    let text = issues(&site);
    assert!(
        text.contains(
            "\"Quick\" and \"Quick\" have the same address; \"Quick\" is at \
             outcome/tugs-quick-"
        ),
        "{text}"
    );
    Ok(())
}

#[tokio::test]
async fn more_than_a_hundred_data_elements_do_not_stop_the_build() -> Result<()>
{
    let elements: String = (0..300)
        .map(|index| {
            format!(
                "ekgid:gauge-{index} a data-element:DataElement ;
  rdfs:label \"Gauge {index}\" .\n"
            )
        })
        .collect();
    let built = harbour(&[("reference/gauges.ttl", &elements)]).await?;
    let site = built.site();
    assert!(site.join("data-element/gauge-299/index.html").exists());
    let list = page(&site, "data/elements");
    assert_eq!(texts(&list, "main li").len(), 302);
    Ok(())
}
