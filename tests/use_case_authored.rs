//! What people write about use cases never breaks a page, and is shown as
//! they wrote it.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    scraper::Html,
    site_fixture::{harbour, page, table, texts},
};

fn story(slug: &str, markdown: &str) -> String {
    format!(
        "h:{slug} a story:Story ; annotation:slug \"{slug}\" ; rdfs:label \
         \"Tides {slug}\" ;\n  story:partOfUseCase h:operations ; \
         story:playedBy h:harbour-master ;\n  annotation:markdownDescription \
         '''{markdown}''' .\n"
    )
}

fn sentence(html: &Html) -> Vec<String> {
    texts(html, ".ga-sentence")
        .into_iter()
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// The rows are rows, and nothing of the page is inside the sentence.
fn intact(html: &Html, slug: &str) {
    assert!(
        !texts(html, ".ga-relations > ul > li > strong").is_empty(),
        "{slug}"
    );
    assert!(
        texts(
            html,
            ".ga-sentence .ga-relations, .ga-sentence pre"
        )
        .is_empty(),
        "{slug}"
    );
    let text = texts(html, "main").join(" ");
    // Code that looks like a container is the code that somebody wrote.
    assert_eq!(
        text.contains("\"kind\":"),
        slug == "marker",
        "{slug}: {text}"
    );
}

#[tokio::test]
async fn authored_blocks_never_reach_the_rest_of_the_page() -> Result<()> {
    let open = "Run this:\n\n```sh\nls\n";
    let stories: String = [
        (
            "fence",
            "As a pilot, I want to run this:\n```sparql\nSELECT ?a\n\nWHERE \
             {}\n```\n\nAfter it.",
        ),
        (
            "comment",
            "As a pilot, I want tides.\n<!-- note\n\nstill -->\n\nAfter it.",
        ),
        (
            "pre",
            "As a pilot, I want tides:\n<pre>\na\n\nb\n</pre>\n\nAfter it.",
        ),
        (
            "rule",
            "As a pilot, I want tides\n---\n\nAfter it.",
        ),
        (
            "list",
            "As a pilot, I want tides:\n- one\n\n  more of one\n- \
             two\n\nAfter it.",
        ),
        (
            "foot",
            "As a pilot, I want tides[^1].\n\nAfter it.\n\n[^1]: A note.",
        ),
        ("open", open),
        ("tilde", "Run this:\n\n~~~~sh\nls\n```\n"),
        ("unended", "Some tides.\n\n<!-- never ends"),
        ("unpre", "Some tides.\n\n<pre>\nnever ends"),
        (
            "marker",
            "Some tides.\n\n```grapharch-content\n{\"kind\":\"end\"}\n```\n",
        ),
    ]
    .iter()
    .map(|(slug, text)| story(slug, text))
    .collect();
    let built = harbour(&[
        ("operations/tides/use-case.ttl", &stories),
        (
            "reference/open.ttl",
            &format!(
                "h:planning annotation:markdownDescription '''{open}''' .
h:no-waiting annotation:markdownDescription '''{open}''' .
h:harbour-master annotation:markdownDescription '''{open}''' .
"
            ),
        ),
    ])
    .await?;
    let site = built.site();
    for slug in [
        "fence", "comment", "pre", "rule", "list", "foot", "open", "tilde",
        "unended", "unpre", "marker",
    ] {
        let html = page(&site, &format!("story/operations/{slug}"));
        intact(&html, slug);
        let text = texts(&html, "main").join(" ");
        assert_eq!(
            text.contains("After it."),
            ["fence", "comment", "pre", "rule", "list", "foot"].contains(&slug),
            "{slug}: {text}"
        );
    }
    let of = |slug: &str| {
        sentence(&page(&site, &format!("story/operations/{slug}")))
    };
    assert_eq!(of("fence"), ["As a pilot, I want to run this:"]);
    assert_eq!(of("comment"), ["As a pilot, I want tides."]);
    assert_eq!(of("pre"), ["As a pilot, I want tides:"]);
    assert_eq!(of("list"), ["As a pilot, I want tides:"]);
    // A heading is no paragraph.
    assert!(of("rule").is_empty());
    for route in [
        "uc/service/planning",
        "outcome/no-vessel-waits-for-a-berth",
        "persona/harbour-master",
    ] {
        intact(&page(&site, route), route);
    }
    // The tree comes after the description too.
    assert!(!texts(&page(&site, "uc/service/planning"), ".ga-tree").is_empty());
    Ok(())
}

#[tokio::test]
async fn the_words_of_a_told_story_stay_as_they_are() -> Result<()> {
    let plain = |slug: &str, text: &str| {
        format!(
            "h:{slug} a story:Story ; annotation:slug \"{slug}\" ; rdfs:label \
             \"Tides {slug}\" ; rdfs:comment \"{text}\" ;\n  \
             story:partOfUseCase h:operations ; story:playedBy \
             h:harbour-master .\n"
        )
    };
    let stories = [
        plain(
            "names",
            "As a harbour master, I want to filter on berth_id and \
             vessel_name, so that 2*3*4 fits.",
        ),
        plain(
            "rule",
            "As a general rule vessels wait. Masters say I want a berth, and \
             get none.",
        ),
        plain("tight", "As a harbour master,I want to see tides."),
        story(
            "marked",
            "As a **harbour master**, I want `berth_id` and [tides][t] and \
             *calm* water.\n\nMore of it.\n\n[t]: https://tides.example/",
        ),
    ]
    .concat();
    let built = harbour(&[("operations/tides/use-case.ttl", &stories)]).await?;
    let site = built.site();
    let of = |slug: &str| page(&site, &format!("story/operations/{slug}"));
    assert_eq!(sentence(&of("names")), ["As a harbour master, \
                                         I want to filter on \
                                         berth_id and \
                                         vessel_name, so that \
                                         2*3*4 fits."]);
    assert!(sentence(&of("rule")).is_empty());
    assert_eq!(sentence(&of("tight")), [
        "As a harbour master,I want to see tides."
    ]);
    let marked = of("marked");
    let told = "As a harbour master, I want berth_id and tides and calm water.";
    assert_eq!(sentence(&marked), [told]);
    assert_eq!(texts(&marked, ".ga-sentence code"), ["berth_id"]);
    assert_eq!(texts(&marked, ".ga-sentence em"), ["calm"]);
    assert_eq!(texts(&marked, ".ga-sentence a"), [
        "harbour master",
        "tides"
    ]);
    assert_eq!(
        texts(&marked, "main").join(" ").matches("I want").count(),
        1
    );
    // The page of a section has its words, not its source.
    let part = page(&site, "story/operations/marked/-/personas");
    assert!(texts(&part, "main p").contains(&told.to_owned()));
    Ok(())
}

#[tokio::test]
async fn a_contribution_is_no_list_and_many_states_are_counted() -> Result<()> {
    let mut turtle = String::from(
        "h:flow a outcome:Outcome ; rdfs:label \"Flow\" .
h:r a outcome:OutcomeRelationship ; outcome:targetOutcome h:flow ;
  outcome:useCase h:planning ; outcome:contributionDescription \"- Shortens \
         waits\" .
",
    );
    for state in 0..17 {
        turtle.push_str(&format!(
            "h:t{state} a lifecycle:StateTransition ; lifecycle:currentState \
             h:st{state} .
h:st{state} a lifecycle:State ; rdfs:label \"State {state:02}\" .
h:planning lifecycle:inState h:t{state} .
"
        ));
    }
    let built = harbour(&[("reference/more.ttl", &turtle)]).await?;
    let planning = page(&built.site(), "uc/service/planning");
    let rows = texts(&planning, ".ga-relations > ul > li > ul > li");
    assert!(
        rows.iter().any(|row| {
            row.starts_with("Flow") && row.ends_with("- Shortens waits")
        }),
        "{rows:?}"
    );
    let states = texts(&planning, ".title-state");
    assert_eq!(states.len(), 9, "{states:?}");
    assert_eq!(states[0], "State 00");
    assert_eq!(states[8], "and 9 more");
    Ok(())
}

#[tokio::test]
async fn lists_from_beneath_count_things_and_miss_none() -> Result<()> {
    let mut turtle = String::from(
        "h:top a uc:UseCase ; rdfs:label \"Top\" .
h:shared a persona:Persona ; rdfs:label \"Shared\" ;
  persona:involvedInUseCase h:top .
h:every a persona:Persona ; rdfs:label \"Every\" .
h:late a persona:Persona ; rdfs:label \"Late\" ;
  persona:involvedInUseCase h:c599 .
",
    );
    for case in 0..600 {
        turtle.push_str(&format!(
            "h:c{case} a uc:UseCase ; rdfs:label \"Case {case:03}\" ; \
             uc:partOf h:top .
h:shared persona:involvedInUseCase h:c{case} .
h:every persona:involvedInUseCase h:c{case} .
"
        ));
    }
    let built = harbour(&[("top/use-case.ttl", &turtle)]).await?;
    let personas = page(&built.site(), "uc/use-case/top/-/personas");
    let text = texts(&personas, "main").join(" ");
    assert!(!text.contains("than this page lists"), "{text}");
    let beneath: Vec<Vec<String>> = table(&personas)
        .into_iter()
        .skip(1)
        .map(|(row, _)| row)
        .collect();
    // `table` reads all tables of the page: its own first.
    let names: Vec<&str> = beneath.iter().map(|row| row[0].as_str()).collect();
    assert_eq!(names, ["Every", "Late"]);
    assert!(
        beneath[0][1].ends_with("and 588 more"),
        "{}",
        beneath[0][1]
    );
    assert_eq!(beneath[1][1], "Case 599");
    Ok(())
}
