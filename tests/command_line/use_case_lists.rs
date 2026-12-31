//! How far outcomes are, what is not due yet, and the values by which the
//! rows of a list can be chosen.
use {
    crate::{page_words, site_fixture},
    anyhow::Result,
    page_words::{all, cell, pilotage, rail, words},
    scraper::{ElementRef, Html, Selector},
    site_fixture::{harbour, page, texts},
    std::fmt::Write,
};

fn found<'a>(html: &'a Html, name: &str) -> ElementRef<'a> {
    html.select(&Selector::parse("main tbody tr").unwrap())
        .find(|row| words(*row).starts_with(name))
        .unwrap_or_else(|| panic!("no row {name}"))
}

/// The values of the cells of a row that a reader can choose by; `-` is
/// before what says that there is none.
fn values(html: &Html, name: &str) -> Vec<Vec<String>> {
    found(html, name)
        .select(&Selector::parse("[data-values]").unwrap())
        .map(|cell| {
            let of = |name| cell.value().attr(name);
            let mut values: Vec<String> =
                serde_json::from_str(of("data-values").unwrap()).unwrap();
            values.extend(of("data-none").map(|none| format!("-{none}")));
            values
        })
        .collect()
}

/// The filled widths of the bar in the row that starts with `name`.
fn bar(html: &Html, name: &str) -> Option<Vec<(String, String)>> {
    let [bar, fill] = [".ga-bar", ".ga-bar > span"]
        .map(|selector| Selector::parse(selector).unwrap());
    let row = found(html, name);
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
    for (name, far) in [
        ("Safe depth", vec!["Deployed", "Deprecated"]),
        ("Recent charts", vec!["Planned"]),
        ("Clean sand", vec!["On trial"]),
    ] {
        assert_eq!(values(&outcomes, name)[0], far, "{name}");
    }
    Ok(())
}

#[tokio::test]
async fn a_state_is_not_deployed_because_of_its_label() -> Result<()> {
    let turtle = "\
ekgid:ebb a uc:UseCase ; rdfs:label \"Ebb\" .
h:live a lifecycle:State ; rdfs:label \"Deployed\" ;
  lifecycle:inLifecycle h:own .
ekgid:read-tide a story:Story ; rdfs:label \"Read the tide\" ;
  story:partOfUseCase ekgid:ebb ; story:contributesTo ekgid:known-tide ;
  lifecycle:inState [ lifecycle:currentState h:live ] .
ekgid:known-tide a outcome:Outcome ; rdfs:label \"Known tide\" .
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

#[tokio::test]
async fn a_filter_knows_what_a_cell_only_counts() -> Result<()> {
    let mut turtle = String::from(
        "ekgid:ebb a uc:UseCase ; rdfs:label \"Ebb\" .\nekgid:flow a \
         uc:UseCase ; rdfs:label \"Flow\" ; uc:partOf ekgid:ebb \
         .\nekgid:known a outcome:Outcome ; rdfs:label \"Known tide\" \
         .\nekgid:sure a outcome:Outcome ; rdfs:label \"Sure tide\" \
         .\nekgid:none a outcome:Outcome ; rdfs:label \"Wanted tide\" \
         .\nekgid:ebb outcome:hasOutcome ekgid:none .\n",
    );
    for state in 1..=10 {
        let label = if state == 10 {
            "Ready 100%".to_owned()
        } else {
            format!("State {state}")
        };
        writeln!(
            turtle,
            "h:s{state} a lifecycle:State ; rdfs:label \"{label}\" ; \
             lifecycle:order {state} ."
        )?;
    }
    for persona in 1..=20 {
        writeln!(
            turtle,
            "ekgid:p{persona} a persona:Persona ; rdfs:label \"{}{persona}\" .",
            if persona == 1 { "Notary " } else { "Pilot " }
        )?;
    }
    let mut story = |name: &str, case: &str, rest: &str| {
        writeln!(
            turtle,
            "ekgid:{name} a story:Story ; rdfs:label \"Story {name}\" ; \
             story:partOfUseCase ekgid:{case} ; {rest} ."
        )
    };
    // Four stories here have an outcome, which leaves one to count.
    for state in 1..=10 {
        story(
            &format!("a{state}"),
            "ebb",
            &format!(
                "story:contributesTo ekgid:known ; lifecycle:inState [ \
                 lifecycle:currentState h:s{state} ]"
            ),
        )?;
    }
    story("b1", "ebb", "story:contributesTo ekgid:known")?;
    for last in [6, 10] {
        story(
            &format!("c{last}"),
            "ebb",
            &format!(
                "story:contributesTo ekgid:sure ; lifecycle:inState [ \
                 lifecycle:currentState h:s{last} ]"
            ),
        )?;
    }
    // Twelve of these have their names in the row.
    let personas = |count: usize| {
        (1..=count)
            .map(|persona| format!("ekgid:p{persona}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for (name, count) in [("d13", 13), ("d20", 20)] {
        story(
            name,
            "flow",
            &format!("story:playedBy {}", personas(count)),
        )?;
    }
    let built = harbour(&[("operations/ebb/use-case.ttl", &turtle)]).await?;
    let site = built.site();
    let outcomes = page(&site, "uc/use-case/ebb/-/outcomes");
    let known = values(&outcomes, "Known tide");
    // All the states, although the row has words for eight.
    let mut far: Vec<String> = (1..=9)
        .rev()
        .map(|state| format!("State {state}"))
        .collect();
    far.insert(0, "Ready 100%".to_owned());
    far.push("-Not stated".to_owned());
    assert_eq!(known[0], far);
    let said = cell(&outcomes, "Known tide", "How far");
    assert!(said.contains("1 Ready 100%"), "{said}");
    assert!(
        said.ends_with("4 Other states · 1 Not stated"),
        "{said}"
    );
    // It is stated here, and by nothing beneath.
    assert_eq!(known[1], ["Its stories"]);
    assert!(cell(&outcomes, "Known tide", "Stated by").contains("more"));
    assert_eq!(
        cell(&outcomes, "Sure tide", "How far"),
        "1 Ready 100% · 1 State 6"
    );
    assert_eq!(values(&outcomes, "Wanted tide"), [
        ["-No story yet"],
        ["This use case"]
    ]);
    // One that is not shown is still a value.
    let stories = page(&site, "uc/use-case/ebb/-/stories");
    for (name, count) in [("Story d13", 13), ("Story d20", 20)] {
        assert_eq!(values(&stories, name)[0].len(), count);
        let more = format!("and {} more", count - 12);
        assert!(cell(&stories, name, "Persona").ends_with(&more));
    }
    assert_eq!(values(&stories, "Story b1")[0], ["-Not stated"]);
    Ok(())
}

#[tokio::test]
async fn a_second_parent_consists_of_the_use_case_too() -> Result<()> {
    let turtle = "\
ekgid:north a uc:UseCase ; rdfs:label \"North quay\" .
ekgid:south a uc:UseCase ; rdfs:label \"South quay\" .
ekgid:crane a uc:UseCase ; rdfs:label \"Crane\" ; uc:partOf ekgid:north , \
                  ekgid:south .
ekgid:lift a story:Story ; rdfs:label \"Lift a load\" ;
  story:partOfUseCase ekgid:crane .
";
    let built = harbour(&[("operations/quays/use-case.ttl", turtle)]).await?;
    let site = built.site();
    let crane = page(&site, "uc/use-case/crane/-/dependencies");
    let text = all(&crane, "main article").join(" ");
    assert!(
        text.contains("North quay") && text.contains("South quay"),
        "{text}"
    );
    for (name, cases) in [("north", 2), ("south", 1)] {
        let route = |part: &str| format!("uc/use-case/{name}-quay/-/{part}");
        let around = page(&site, &route("dependencies"));
        assert_eq!(
            texts(&around, ".ga-surroundings a"),
            ["Crane"],
            "{name}"
        );
        let place = page(&site, &route("ownership"));
        assert_eq!(cell(&place, "Crane", "Stories"), "1");
        let quality = page(&site, &route("quality"));
        let contents = all(&quality, ".ga-checks > ul > li")
            .into_iter()
            .find(|check| check.starts_with("Use cases have contents"))
            .unwrap();
        // The story counts beneath the first parent only.
        assert!(
            contents.contains(&format!("{cases} of {cases}")),
            "{contents}"
        );
        let part = all(&quality, "main tbody tr");
        assert_eq!(part.len(), 1, "{part:?}");
        assert_eq!(
            part[0].contains("Counts beneath North quay"),
            name == "south",
            "{part:?}"
        );
    }
    Ok(())
}
