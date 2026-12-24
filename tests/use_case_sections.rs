//! The section pages of a use case say how it stands: its score, what
//! surrounds it, and how far its outcomes, personas and stories are.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    scraper::{ElementRef, Html, Selector},
    site_fixture::{
        Built,
        build_prepared,
        copy,
        harbour,
        page,
        prepare,
        texts,
    },
    std::path::Path,
};

const PILOTAGE: &str = "uc/area/pilotage";

/// The harbour with the files of `use-case-sections`.
async fn pilotage() -> Result<Built> {
    let (root, source) = prepare("use-cases")?;
    let more = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/chapters/use-case-sections");
    for folder in ["operations", "reference"] {
        copy(&more.join(folder), &source.join(folder));
    }
    build_prepared(root, source).await
}

fn words(node: ElementRef<'_>) -> String {
    node.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn all(html: &Html, selector: &str) -> Vec<String> {
    html.select(&Selector::parse(selector).unwrap())
        .map(words)
        .collect()
}

/// The cells of the row that starts with `name`, by the heading of each.
fn row(html: &Html, name: &str) -> Vec<(String, String)> {
    let cells = Selector::parse("td").unwrap();
    for table in html.select(&Selector::parse("main table").unwrap()) {
        let heads = table
            .select(&Selector::parse("th").unwrap())
            .map(words)
            .collect::<Vec<_>>();
        for row in table.select(&Selector::parse("tbody tr").unwrap()) {
            let row: Vec<String> = row.select(&cells).map(words).collect();
            if row.first().is_some_and(|first| first.starts_with(name)) {
                return heads.into_iter().zip(row).collect();
            }
        }
    }
    panic!("no row {name}: {:?}", texts(html, "main table"));
}

/// The cell of the row `name` beneath `head`.
fn cell(html: &Html, name: &str, head: &str) -> String {
    row(html, name)
        .into_iter()
        .find(|(of, _)| of == head)
        .unwrap_or_else(|| panic!("no column {head}"))
        .1
}

fn rail(html: &Html, part: &str) -> String {
    all(html, ".page-rail li")
        .into_iter()
        .find_map(|entry| Some(entry.strip_prefix(part)?.trim().to_owned()))
        .unwrap()
}

/// What the check `name` found and what misses it.
fn check(html: &Html, name: &str) -> (String, Vec<String>) {
    let strong = Selector::parse("strong").unwrap();
    html.select(&Selector::parse(".ga-checks > ul > li").unwrap())
        .find(|item| {
            item.select(&strong)
                .next()
                .is_some_and(|found| words(found) == name)
        })
        .map(|item| {
            let measure = Selector::parse(".ga-measure-text").unwrap();
            let links = Selector::parse("a").unwrap();
            (
                item.select(&measure).map(words).collect::<String>(),
                item.select(&links).map(words).collect(),
            )
        })
        .unwrap_or_else(|| panic!("no check {name}"))
}

#[tokio::test]
async fn the_score_is_the_mean_of_what_can_be_measured_beneath() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let quality = page(&site, &format!("{PILOTAGE}/-/quality"));
    // 27 of 37 are described, and 1 of 3 stories has a scenario.
    assert_eq!(texts(&quality, ".ga-score > p > strong"), ["53%"]);
    assert_eq!(rail(&quality, "Quality"), "53%");
    let cards = all(&quality, ".ga-score > ul > li");
    assert!(
        cards[0].starts_with("Described 27 of 37"),
        "{cards:?}"
    );
    assert!(cards[1].starts_with("Tested 1 of 3"), "{cards:?}");
    let said = all(&quality, ".ga-score > p").join(" ");
    assert!(
        said.contains(
            "this use case and the 2 beneath it, with their 4 stories"
        ),
        "{said}"
    );
    // A story that two use cases have counts once, and one that is planned
    // is not asked for what comes later.
    for (name, found, missing) in [
        (
            "Use cases have a stereotype",
            "2 of 3",
            &["Night pilotage"][..],
        ),
        ("Stories name a persona", "3 of 4", &[
            "Warn about fog",
        ]),
        ("Stories contribute to an outcome", "4 of 4", &[]),
        ("Stories state how far they are", "3 of 4", &[
            "Change a booking",
        ]),
        ("Stories have an implementation", "2 of 3", &[
            "See who is on duty",
        ]),
        ("Stories state their data elements", "2 of 3", &[
            "See who is on duty",
        ]),
        ("Stories have a scenario", "1 of 3", &[
            "Change a booking",
            "See who is on duty",
        ]),
    ] {
        let (measured, unmet) = check(&quality, name);
        assert_eq!(measured, found, "{name}");
        assert_eq!(unmet, missing, "{name}");
    }
    let text = all(&quality, "main article").join(" ");
    assert!(text.contains("1 story is not asked"), "{text}");
    assert!(!text.to_lowercase().contains("passed"), "{text}");
    // The parts beneath, the lowest first.
    let parts: Vec<String> = all(&quality, "main table tbody td:first-child");
    assert_eq!(parts, ["Night pilotage", "Boarding"]);
    assert_eq!(cell(&quality, "Boarding", "Score"), "57%");
    assert_eq!(cell(&quality, "Night pilotage", "Score"), "0%");
    assert_eq!(
        cell(&quality, "Night pilotage", "Tested"),
        "Nothing to measure"
    );

    // A group with nothing to measure says so and is not in the mean.
    let night = page(&site, "uc/use-case/night/-/quality");
    assert_eq!(texts(&night, ".ga-score > p > strong"), ["0%"]);
    let cards = all(&night, ".ga-score > ul > li");
    assert!(
        cards[1].contains("Nothing to measure"),
        "{cards:?}"
    );
    Ok(())
}

#[tokio::test]
async fn an_outcome_says_who_states_it_and_how_far_it_is() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let outcomes = page(&site, &format!("{PILOTAGE}/-/outcomes"));
    let safe = |head| cell(&outcomes, "Safe passage", head);
    assert_eq!(
        safe("How far"),
        "1 of 3 deployed · 1 Planned · 1 Not stated"
    );
    assert_eq!(
        (
            safe("Stories"),
            safe("Personas"),
            safe("Data elements")
        ),
        ("3".into(), "2".into(), "2".into())
    );
    assert!(safe("Stated by").contains("This use case"));
    assert!(safe("Stated by").contains("Its stories"));
    assert_eq!(
        safe("Outcome"),
        "Safe passage Every vessel reaches its berth without damage."
    );
    assert_eq!(
        cell(&outcomes, "Rested pilots", "How far"),
        "No story yet"
    );
    assert_eq!(
        cell(&outcomes, "Rested pilots", "Stated by"),
        "Use cases beneath"
    );
    assert_eq!(
        cell(&outcomes, "Pilots on time", "How far"),
        "1 of 2 deployed · 1 In progress"
    );
    // No state at all.
    let berths = page(&site, "uc/service/planning/-/outcomes");
    assert_eq!(
        cell(&berths, "No vessel waits for a berth", "Stories"),
        "1"
    );
    Ok(())
}

#[tokio::test]
async fn a_persona_says_who_names_it_and_its_stories() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let personas = page(&site, &format!("{PILOTAGE}/-/personas"));
    for (name, by, here, in_all, outcomes) in [
        ("Port authority", "This use case", "0", "0", "0"),
        ("Pilot planner", "Stories beneath", "2", "2", "2"),
    ] {
        for (head, value) in [
            ("Named by", by),
            ("Stories here", here),
            ("Stories in all", in_all),
            ("Outcomes", outcomes),
        ] {
            assert_eq!(
                cell(&personas, name, head),
                value,
                "{name}: {head}"
            );
        }
    }
    assert!(
        cell(&personas, "Ship's agent", "Named by").contains("Its stories")
    );
    Ok(())
}

#[tokio::test]
async fn all_rows_and_no_controls_show_without_a_script() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let stories = page(&site, &format!("{PILOTAGE}/-/stories"));
    assert_eq!(
        cell(&stories, "Change a booking", "Scenarios"),
        "No scenario yet"
    );
    assert_eq!(cell(&stories, "Book a pilot", "Scenarios"), "1");
    assert_eq!(
        cell(&stories, "Book a pilot", "Data elements"),
        "2"
    );
    assert_eq!(
        cell(&stories, "Warn about fog", "Persona"),
        "Not stated"
    );
    assert_eq!(all(&stories, "main tbody tr").len(), 4);
    assert!(all(&stories, "main tbody tr[hidden]").is_empty());
    assert!(all(&stories, "main input, main fieldset").is_empty());
    // One filter holds the rows of the use case and those from beneath.
    let filters = Selector::parse(".ga-listing").unwrap();
    let filters: Vec<_> = stories.select(&filters).collect();
    assert_eq!(filters.len(), 1);
    assert_eq!(
        filters[0].value().attr("data-filters"),
        Some(r#"["Persona","Stereotype"]"#)
    );
    let tables = Selector::parse("table").unwrap();
    assert_eq!(filters[0].select(&tables).count(), 2);
    let outcomes = page(&site, &format!("{PILOTAGE}/-/outcomes"));
    let states = Selector::parse(".ga-listing [data-value]").unwrap();
    let values: Vec<_> = outcomes
        .select(&states)
        .filter_map(|value| value.value().attr("data-value"))
        .collect();
    for value in ["Deployed", "Not stated", "No story yet", "This use case"] {
        assert!(values.contains(&value), "{value}: {values:?}");
    }
    Ok(())
}

#[tokio::test]
async fn the_dependencies_are_drawn_and_listed() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let route = format!("{PILOTAGE}/-/dependencies");
    let dependencies = page(&site, &route);
    assert_eq!(rail(&dependencies, "Dependencies"), "5");
    let side = |side: &str| {
        all(
            &dependencies,
            &format!(".ga-surroundings > ul:{side} > li > strong"),
        )
    };
    assert_eq!(side("first-child"), ["Part of", "Used by"]);
    assert_eq!(side("last-child"), ["Consists of", "Its stories"]);
    assert_eq!(all(&dependencies, ".ga-surroundings > p"), [
        "Pilotage"
    ]);
    let drawn = all(&dependencies, ".ga-surroundings li li a");
    let listed = all(&dependencies, "main tbody td:first-child");
    assert_eq!(drawn, [
        "Operations",
        "Customs Clearance",
        "Boarding",
        "Night pilotage",
        "Change a booking"
    ]);
    assert_eq!(listed, drawn);
    // The second parent is there too.
    let night = page(&site, "uc/use-case/night/-/dependencies");
    assert_eq!(rail(&night, "Dependencies"), "2");
    Ok(())
}

#[tokio::test]
async fn a_large_group_counts_the_others_and_a_cycle_ends() -> Result<()> {
    use std::fmt::Write;
    let mut parts = String::from(
        "h:ebb a uc:UseCase ; rdfs:label \"Ebb\" ; uc:partOf h:flow .
h:flow a uc:UseCase ; rdfs:label \"Flow\" ; uc:partOf h:ebb .\n",
    );
    for part in 0..20 {
        writeln!(
            parts,
            "h:part{part} a uc:UseCase ; rdfs:label \"Part {part:02}\" ;
  uc:partOf h:ebb , h:flow ."
        )?;
    }
    let built = harbour(&[("operations/tide/use-case.ttl", &parts)]).await?;
    let site = built.site();
    let ebb = page(&site, "uc/use-case/ebb/-/dependencies");
    let drawn = all(&ebb, ".ga-surroundings li li").join(" ");
    assert!(drawn.contains("and 1"), "{drawn}");
    // Every use case beneath once, whatever the number of its parents.
    let scores: Vec<String> = ["ebb", "flow"]
        .iter()
        .map(|slug| {
            let quality = page(&site, &format!("uc/use-case/{slug}/-/quality"));
            check(&quality, "Use cases are described").0
        })
        .collect();
    assert!(
        scores.contains(&"0 of 22".to_owned()),
        "{scores:?}"
    );
    let html = page(&site, "uc/use-case/ebb/-/quality");
    let (_, missing) = check(&html, "Use cases are described");
    assert!(missing.len() <= 12, "{missing:?}");
    Ok(())
}

#[tokio::test]
async fn a_long_chain_of_use_cases_has_its_pages() -> Result<()> {
    use std::fmt::Write;
    let mut chain =
        String::from("h:c0 a uc:UseCase ; rdfs:label \"Link 0\" .\n");
    for link in 1..80 {
        writeln!(
            chain,
            "h:c{link} a uc:UseCase ; rdfs:label \"Link {link}\" ;
  uc:partOf h:c{} .",
            link - 1
        )?;
    }
    let built = harbour(&[("operations/chain/use-case.ttl", &chain)]).await?;
    let site = built.site();
    let quality = page(&site, "uc/use-case/link-0/-/quality");
    let (found, _) = check(&quality, "Use cases are described");
    assert_eq!(found, "0 of 80");
    let last = page(&site, "uc/use-case/link-79/-/quality");
    assert_eq!(rail(&last, "Quality"), "0%");
    Ok(())
}

/// The filled widths of the bar in the row that starts with `name`.
fn bar(html: &Html, name: &str) -> Option<Vec<(String, String)>> {
    let [rows, bar, fill] = ["main tbody tr", ".ga-bar", ".ga-bar > span"]
        .map(|selector| Selector::parse(selector).unwrap());
    let row = html
        .select(&rows)
        .find(|row| words(*row).starts_with(name))
        .unwrap_or_else(|| panic!("no row {name}"));
    row.select(&bar).next()?;
    Some(
        row.select(&fill)
            .map(|part| {
                let of = |name| part.value().attr(name).unwrap().to_owned();
                (of("class"), of("style"))
            })
            .collect(),
    )
}

#[tokio::test]
async fn only_deployed_stories_fill_the_bar_of_an_outcome() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let outcomes = page(&site, "uc/area/dredging/-/outcomes");
    // One that is retired is not deployed any more.
    assert_eq!(
        cell(&outcomes, "Safe depth", "How far"),
        "1 of 2 deployed · 1 Deprecated"
    );
    let part = |class: &str, width: &str| {
        (class.to_owned(), format!("width:{width}%"))
    };
    assert_eq!(
        bar(&outcomes, "Safe depth"),
        Some(vec![
            part("ga-part-1", "50.00"),
            part("ga-part-2", "50.00")
        ])
    );
    // What is only planned fills nothing.
    assert_eq!(
        cell(&outcomes, "Recent charts", "How far"),
        "0 of 2 deployed · 2 Planned"
    );
    assert_eq!(
        bar(&outcomes, "Recent charts"),
        Some(vec![part("ga-part-2", "100.00")])
    );
    // A lifecycle without that state has no bar.
    assert_eq!(
        cell(&outcomes, "Clean sand", "How far"),
        "1 On trial"
    );
    assert_eq!(bar(&outcomes, "Clean sand"), None);
    // The filter offers what some story is, and no more.
    let values = Selector::parse("main tbody td:nth-child(2) [data-value]");
    let mut values: Vec<_> = outcomes
        .select(&values.unwrap())
        .filter_map(|value| value.value().attr("data-value"))
        .collect();
    values.sort_unstable();
    assert_eq!(values, [
        "Deployed",
        "Deprecated",
        "On trial",
        "Planned"
    ]);
    Ok(())
}

#[tokio::test]
async fn a_state_is_not_deployed_because_of_its_label() -> Result<()> {
    let turtle = "\
h:ebb a uc:UseCase ; rdfs:label \"Ebb\" .
h:live a lifecycle:State ; rdfs:label \"Deployed\" ;
  lifecycle:inLifecycle h:own .
h:read-tide a story:Story ; rdfs:label \"Read the tide\" ;
  story:partOfUseCase h:ebb ; story:contributesTo h:known-tide ;
  lifecycle:inState [ lifecycle:currentState h:live ] .
h:known-tide a outcome:Outcome ; rdfs:label \"Known tide\" .
";
    let built = harbour(&[("operations/ebb/use-case.ttl", turtle)]).await?;
    let outcomes = page(&built.site(), "uc/use-case/ebb/-/outcomes");
    assert_eq!(
        cell(&outcomes, "Known tide", "How far"),
        "1 Deployed"
    );
    assert_eq!(bar(&outcomes, "Known tide"), None);
    Ok(())
}

#[tokio::test]
async fn what_is_not_due_yet_says_what_is_there() -> Result<()> {
    let built = pilotage().await?;
    let site = built.site();
    let quality = page(&site, "uc/service/soundings/-/quality");
    let card = &all(&quality, ".ga-score > ul > li")[1];
    assert!(
        card.starts_with(
            "Tested None is due yet. 1 of 2 stories already has a scenario."
        ),
        "{card}"
    );
    let said = all(&quality, ".ga-score > p").join(" ");
    assert!(
        said.contains(
            "Nothing in the other group is due yet, so it is left out."
        ),
        "{said}"
    );
    let text = all(&quality, "main article").join(" ");
    for part in [
        "None is due yet. No story has an implementation yet.",
        "None is due yet. No story states its data elements yet.",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("Nothing to measure"), "{text}");
    // The score is that of the other group alone.
    let score = texts(&quality, ".ga-score > p > strong");
    assert_eq!(rail(&quality, "Quality"), score[0]);
    let above = page(&site, "uc/area/dredging/-/quality");
    assert_eq!(
        cell(&above, "Soundings", "Tested"),
        "Not due yet · 1 of 2"
    );
    Ok(())
}
