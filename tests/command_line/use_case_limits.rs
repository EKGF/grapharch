//! What the pages of use cases do when a repository is not small or tidy: an
//! address that is taken, more things than a website has room for, a text
//! that is too long for a list. None of it stops a build.
use {
    crate::site_fixture,
    anyhow::{Result, ensure},
    scraper::{Html, Selector},
    site_fixture::{Built, build_prepared, page, prepare, texts},
    std::path::Path,
    tokio::process::Command,
};

const PREFIXES: &str =
    "@prefix uc: <https://ekgf.org/ontology/use-case#> .
@prefix story: <https://ekgf.org/ontology/story#> \
     .
@prefix data-element: <https://ekgf.org/ontology/data-element#> .
@prefix \
     outcome: <https://ekgf.org/ontology/outcome#> .
@prefix persona: <https://ekgf.org/ontology/persona#> \
     .
@prefix annotation: <https://ekgf.org/ontology/annotation#> .
@prefix skos: \
     <http://www.w3.org/2004/02/skos/core#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> \
     .
@prefix h: <https://harbour.example/id/> .
";

fn add(source: &Path, files: &[(&str, &str)]) -> Result<()> {
    for (path, text) in files {
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let prefixes = if path.extension().is_some_and(|e| e == "ttl") {
            PREFIXES
        } else {
            ""
        };
        std::fs::write(path, format!("{prefixes}{text}"))?;
    }
    Ok(())
}

async fn harbour(files: &[(&str, &str)]) -> Result<Built> {
    let (root, source) = prepare("use-cases")?;
    add(&source, files)?;
    build_prepared(root, source).await
}

/// [`harbour`] with things that are blank nodes, which have no EKGID.
async fn harbour_of_blank_nodes(files: &[(&str, &str)]) -> Result<Built> {
    let (root, source) = prepare("use-cases")?;
    add(&source, files)?;
    site_fixture::build_with_errors(root, source).await
}

fn issues(site: &Path) -> String {
    let html =
        std::fs::read_to_string(site.join("quality-issues.html")).unwrap();
    texts(&Html::parse_document(&html), "body").join(" ")
}

/// Every link of the page at `route` with its text, as a website path.
fn links(site: &Path, route: &str, selector: &str) -> Vec<(String, String)> {
    let base =
        url::Url::parse(&format!("https://harbour.example/{route}/")).unwrap();
    page(site, route)
        .select(&Selector::parse(selector).unwrap())
        .filter_map(|link| {
            let target = base.join(link.value().attr("href")?).ok()?;
            Some((
                link.text().collect::<String>().trim().to_owned(),
                target.path().trim_matches('/').to_owned() +
                    &target
                        .fragment()
                        .map(|fragment| format!("#{fragment}"))
                        .unwrap_or_default(),
            ))
        })
        .collect()
}

fn target(site: &Path, route: &str, selector: &str, text: &str) -> String {
    let links = links(site, route, selector);
    links
        .iter()
        .find(|(label, _)| label == text)
        .unwrap_or_else(|| panic!("{route}: no {text:?} in {links:?}"))
        .1
        .clone()
}

const PIER: &str = "ekgid:pier a uc:UseCase ; rdfs:label \"Pier\" ;
  rdfs:comment \"Keeps the pier.\" ; outcome:hasOutcome ekgid:dry .
ekgid:walk a story:Story ; rdfs:label \"Walk the pier\" ;
  rdfs:comment \"See it all.\" ; story:partOfUseCase ekgid:mole ;
  story:playedBy ekgid:warden ; outcome:hasOutcome ekgid:dry ;
  story:input [ data-element:dataElement ekgid:plank ] .
ekgid:mole a uc:UseCase ; rdfs:label \"Mole\" .
ekgid:dry a outcome:Outcome ; rdfs:label \"Dry feet\" .
ekgid:warden a persona:Persona ; rdfs:label \"Warden\" .
ekgid:plank a data-element:DataElement ; rdfs:label \"Plank\" .
ekgid:tide a data-element:DataElement ; rdfs:label \"Tide\" .
";

#[tokio::test]
async fn an_authored_page_keeps_its_address() -> Result<()> {
    // The last is the address of a part, and moves all of the persona.
    let authored = [
        ("uc/use-case/pier", "Pier", "uc"),
        (
            "story/planning/list-free-berths",
            "List the free berths",
            "persona/harbour-master",
        ),
        (
            "outcome/dry-feet",
            "Dry feet",
            "story/mole/walk-the-pier",
        ),
        ("data-element/tide", "Tide", "data/elements/-/all"),
        (
            "persona/warden/-/stories",
            "Warden",
            "story/mole/walk-the-pier",
        ),
    ];
    let paths = authored.map(|(route, ..)| format!("{route}.md"));
    let mut files = vec![("operations/pier/use-case.ttl", PIER)];
    files.extend(paths.iter().map(|path| (path.as_str(), "# By hand\n")));
    // The list of all data elements gives way too.
    files.push(("data/elements.md", "# My elements\n"));
    let built = harbour(&files).await?;
    let site = built.site();
    let issues = issues(&site);
    let list = "data/elements/-/all";
    assert_eq!(texts(&page(&site, list), "h1"), ["Data Elements"]);
    assert_eq!(texts(&page(&site, "data/elements"), "h1"), [
        "My elements"
    ]);
    for ((route, title, from), path) in authored.into_iter().zip(&paths) {
        assert_eq!(
            texts(&page(&site, route), "h1"),
            ["By hand"],
            "{route}"
        );
        assert!(
            issues.contains(&format!("because {path} has that address")),
            "{path}: {issues}"
        );
        // The thing is elsewhere, and what names it leads there.
        let own = route.split("/-/").next().unwrap();
        let (parent, name) = own.rsplit_once('/').unwrap();
        let moved = std::fs::read_dir(site.join(parent))?
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .find(|found| found.starts_with(&format!("{name}-")))
            .map(|found| format!("{parent}/{found}"))
            .unwrap_or_else(|| panic!("{title} has no page of its own"));
        assert_eq!(texts(&page(&site, &moved), "h1"), [title]);
        assert_eq!(target(&site, from, "main a", title), moved);
        for (_, part) in links(&site, &moved, ".page-rail a") {
            assert!(part.starts_with(&moved), "{moved}: {part}");
            page(&site, &part);
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_long_sidebar_shows_the_page_and_leads_to_the_full_list() -> Result<()>
{
    let elements: String = (0..600)
        .map(|index| {
            format!(
                "ekgid:gauge-{index} a data-element:DataElement ;
  rdfs:label \"Gauge {index:03}\" .\n"
            )
        })
        .collect();
    let built = harbour(&[("reference/gauges.ttl", &elements)]).await?;
    let site = built.site();
    let route = "data-element/gauge-411";
    let gauge = page(&site, route);
    assert_eq!(
        texts(&gauge, ".repository-sidebar a[aria-current=page]"),
        ["Gauge 411"]
    );
    let shown = texts(&gauge, ".repository-sidebar .sidebar-link");
    assert!(shown.len() < 130, "{} entries", shown.len());
    assert!(shown.contains(&"Gauge 410".to_owned()));
    assert!(shown.contains(&"Gauge 412".to_owned()));
    assert_eq!(
        target(&site, route, ".repository-sidebar a", "All 602"),
        "data/elements"
    );
    let bytes = std::fs::metadata(site.join(route).join("index.html"))?.len();
    assert!(bytes < 80_000, "{bytes} bytes");
    // The list has them all.
    assert_eq!(
        texts(&page(&site, "data/elements"), "main li").len(),
        602
    );
    // Lists of ordinary size have every entry.
    let berths = page(&site, "uc/area/berths");
    assert!(
        !texts(&berths, ".repository-sidebar a").iter().any(|text| {
            text.starts_with("All ") &&
                text != "All 602" &&
                text != "All use cases"
        })
    );
    Ok(())
}

#[tokio::test]
async fn a_text_is_never_lost_without_a_word() -> Result<()> {
    let long = format!(
        "{}the end of it.",
        "The tide goes in and out. ".repeat(20)
    );
    let text = format!(
        "ekgid:pier a uc:UseCase ; rdfs:label \"Pier\" ;
  outcome:hasOutcome [ a outcome:Outcome ; rdfs:label \"Dry feet\" ;
    rdfs:comment \"{long}\" ] , ekgid:calm .
ekgid:quay a uc:UseCase ; rdfs:label \"Quay\" ;
  outcome:hasOutcome [ a outcome:Outcome ; rdfs:label \"Dry feet\" ] .
ekgid:walk a story:Story ; rdfs:label \"Walk\" ; story:partOfUseCase \
         ekgid:pier ;
  story:playedBy [ a persona:Persona ; rdfs:label \"Passer-by\" ;
    rdfs:comment \"{long}\" ] .
ekgid:calm a outcome:Outcome ; rdfs:label \"Calm\" ;
  rdfs:comment \"Calm water.\" ;
  annotation:markdownDescription \"See [the notes](../../notes.md).\" .
ekgid:tide a data-element:DataElement ; rdfs:label \"Tide\" ;
  skos:definition \"{long}\" ;
  annotation:markdownDescription \"Measured **twice** a day.\" .
"
    );
    let files = [
        ("operations/pier/use-case.ttl", text.as_str()),
        ("notes.md", "# Notes\n"),
    ];
    let built = harbour_of_blank_nodes(&files).await?;
    let site = built.site();
    let said = |route: &str| texts(&page(&site, route), "main").join(" ");
    let tide = said("data-element/tide");
    assert!(tide.contains("the end of it."), "{tide}");
    assert!(tide.contains("Measured twice a day."), "{tide}");
    for route in ["outcome/pier-dry-feet", "persona/passer-by"] {
        assert!(said(route).contains("the end of it."), "{route}");
    }
    assert!(site.join("outcome/quay-dry-feet/index.html").exists());
    // A relative link is read from the file that has it.
    assert_eq!(
        target(&site, "outcome/calm", "main a", "the notes"),
        "notes"
    );
    assert!(!issues(&site).contains("links to \""));
    // The addresses are the same in every build, although nothing in the
    // source identifies these things.
    let again = harbour_of_blank_nodes(&files).await?;
    for kind in ["outcome", "persona"] {
        let names = |site: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(site.join(kind))
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(&site), names(&again.site()));
    }
    Ok(())
}

#[tokio::test]
async fn a_page_that_is_too_long_ends_between_two_rows() -> Result<()> {
    let rows: String = (0..6000)
        .map(|index| {
            format!("| Crane {index} | lifts what the quay can bear |\n")
        })
        .collect();
    let text = format!(
        "ekgid:cranes a uc:UseCase ; rdfs:label \"Cranes\" ;
  uc:partOf ekgid:operations ;
  annotation:markdownDescription \"\"\"The cranes.

| Crane | Use |
| --- | --- |
{rows}\"\"\" .
"
    );
    let built = harbour(&[("operations/cranes/use-case.ttl", &text)]).await?;
    let site = built.site();
    let cranes = page(&site, "uc/use-case/cranes");
    let shown = texts(&cranes, "main tbody tr");
    assert!(
        (3000..6000).contains(&shown.len()),
        "{}",
        shown.len()
    );
    assert!(
        shown.last().unwrap().contains("the quay can bear"),
        "{shown:?}"
    );
    assert!(
        texts(&cranes, "main")
            .join(" ")
            .contains("The rest does not fit on this page.")
    );
    assert!(
        issues(&site)
            .contains("uc/use-case/cranes/ is longer than a page can be")
    );
    Ok(())
}

/// More pages than a website has room for: each thing then has one page, and
/// its rail leads to the parts of that page.
#[tokio::test]
async fn parts_share_a_page_when_there_is_no_room() -> Result<()> {
    let mut text = String::from(
        "ekgid:yard a uc:UseCase ; rdfs:label \"Yard\" ; uc:partOf \
         ekgid:operations .
",
    );
    for index in 0..1500 {
        text.push_str(&format!(
            "ekgid:job-{index} a story:Story ; rdfs:label \"Job {index}\" ;
  rdfs:comment \"Do it.\" ; story:partOfUseCase ekgid:yard ;
  story:playedBy ekgid:harbour-master ;
  outcome:hasOutcome ekgid:done ;
  story:input [ data-element:dataElement ekgid:tool ] ;
  story:output [ data-element:dataElement ekgid:tool ] .\n"
        ));
    }
    text.push_str(
        "ekgid:done a outcome:Outcome ; rdfs:label \"Done\" .
ekgid:tool a data-element:DataElement ; rdfs:label \"Tool\" .\n",
    );
    let built = harbour(&[("operations/yard/use-case.ttl", &text)]).await?;
    let site = built.site();
    let route = "story/yard/job-7";
    assert!(!site.join(route).join("-").exists());
    let rail = links(&site, route, ".page-rail a");
    assert_eq!(rail[0], ("Overview".into(), route.into()));
    let story = page(&site, route);
    for (label, target) in &rail[1..] {
        let anchor = target
            .strip_prefix(&format!("{route}#"))
            .unwrap_or_else(|| panic!("{label} leads to {target}"));
        assert_eq!(
            story
                .select(&Selector::parse(&format!("h2#{anchor}")).unwrap())
                .count(),
            1,
            "{label}"
        );
    }
    let labels: Vec<_> = rail.iter().map(|(label, _)| label.as_str()).collect();
    assert!(
        labels.contains(&"Files 1") &&
            labels.iter().any(|l| l.starts_with("Quality")),
        "{labels:?}"
    );
    assert!(issues(&site).contains("the parts of each story are together"));
    Ok(())
}

/// What a changed stereotype leaves behind is gone after the next build.
#[tokio::test]
async fn a_changed_stereotype_moves_the_pages() -> Result<()> {
    let (root, source) = prepare("use-cases")?;
    let kinds = |kind: &str| {
        format!(
            "h:goal a outcome:OutcomeStereoType ; rdfs:label \"Goal\" .
h:gain a outcome:OutcomeStereoType ; rdfs:label \"Gain\" .
ekgid:pier a uc:UseCase ; rdfs:label \"Pier\" ; outcome:hasOutcome ekgid:dry .
ekgid:dry a outcome:Outcome ; rdfs:label \"Dry\" ; outcome:stereotype h:{kind} \
             .
"
        )
    };
    let output = root.path().join("output");
    let state = root.path().join("state");
    for (kind, gone) in [("goal", "gain"), ("gain", "goal")] {
        add(&source, &[(
            "operations/pier/use-case.ttl",
            &kinds(kind),
        )])?;
        site_fixture::test_ekgids::name(&source);
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline", "--strict"])
            .arg(&source)
            .arg("--output")
            .arg(&output)
            .env("XDG_CACHE_HOME", &state)
            .output()
            .await?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let site = output.join("site");
        assert!(
            site.join("outcome")
                .join(kind)
                .join("dry/index.html")
                .exists()
        );
        assert!(!site.join("outcome").join(gone).exists());
        assert_eq!(
            target(
                &site,
                "uc/use-case/pier/-/outcomes",
                "main article a",
                "Dry"
            ),
            format!("outcome/{kind}/dry")
        );
    }
    Ok(())
}
