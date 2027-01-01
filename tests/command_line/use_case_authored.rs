//! What people write about use cases never breaks a page, and is shown as
//! they wrote it.
use {
    crate::site_fixture,
    anyhow::Result,
    scraper::Html,
    site_fixture::{harbour, page, table, texts},
};

fn story(slug: &str, markdown: &str) -> String {
    format!(
        "ekgid:{slug} a story:Story ; annotation:slug \"{slug}\" ; rdfs:label \
         \"Tides {slug}\" ;\n  story:partOfUseCase ekgid:operations ; \
         story:playedBy ekgid:harbour-master ;\n  \
         annotation:markdownDescription '''{markdown}''' .\n"
    )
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
                "ekgid:planning annotation:markdownDescription '''{open}''' .
ekgid:no-waiting annotation:markdownDescription '''{open}''' .
ekgid:harbour-master annotation:markdownDescription '''{open}''' .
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
async fn what_people_write_about_a_story_is_beside_its_sentence() -> Result<()>
{
    let written = "As a **pilot**, I want `berth_id` and [tides][t].\n\nMore \
                   of it.\n\n[t]: https://tides.example/";
    let stories = [
        "ekgid:plain a story:Story ; annotation:slug \"plain\" ; rdfs:label \
         \"See the tides\" ; story:partOfUseCase ekgid:operations ; \
         story:playedBy ekgid:harbour-master ;\n  rdfs:comment \"As a pilot, \
         I want berth_id, so that 2*3*4 fits. More of it.\" .\n"
            .to_owned(),
        story("marked", written),
    ]
    .concat();
    let built = harbour(&[("operations/tides/use-case.ttl", &stories)]).await?;
    let site = built.site();
    let plain = page(&site, "story/operations/plain");
    let sentence = "As a Harbour master, I want to see the tides.";
    assert_eq!(texts(&plain, ".ga-sentence"), [sentence]);
    let note = "As a pilot, I want berth_id, so that 2*3*4 fits. More of it.";
    let paragraphs = texts(&plain, "main p");
    assert_eq!(
        paragraphs.iter().filter(|text| *text == note).count(),
        1,
        "{paragraphs:?}"
    );
    let marked = page(&site, "story/operations/marked");
    assert_eq!(texts(&marked, ".ga-sentence"), ["As a Harbour \
                                                 master, I want \
                                                 \u{201c}Tides \
                                                 marked\u{201d}.\
                                                 "]);
    let paragraphs = texts(&marked, "main p");
    for note in ["As a pilot, I want berth_id and tides.", "More of it."] {
        assert!(
            paragraphs.contains(&note.to_owned()),
            "{paragraphs:?}"
        );
    }
    // Every other page of the story opens with the sentence alone.
    let part = page(&site, "story/operations/plain/-/personas");
    let paragraphs = texts(&part, "main p");
    assert!(
        paragraphs.contains(&sentence.to_owned()),
        "{paragraphs:?}"
    );
    assert!(!paragraphs.contains(&note.to_owned()));
    Ok(())
}

#[tokio::test]
async fn a_contribution_is_no_list_and_many_states_are_counted() -> Result<()> {
    let mut turtle = String::from(
        "ekgid:flow a outcome:Outcome ; rdfs:label \"Flow\" .
h:r a outcome:OutcomeRelationship ; outcome:targetOutcome ekgid:flow ;
  outcome:useCase ekgid:planning ; outcome:contributionDescription \"- \
         Shortens waits\" .
",
    );
    for state in 0..17 {
        turtle.push_str(&format!(
            "h:t{state} a lifecycle:StateTransition ; lifecycle:currentState \
             h:st{state} .
h:st{state} a lifecycle:State ; rdfs:label \"State {state:02}\" .
ekgid:planning lifecycle:inState h:t{state} .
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
        "ekgid:top a uc:UseCase ; rdfs:label \"Top\" .
ekgid:shared a persona:Persona ; rdfs:label \"Shared\" ;
  persona:involvedInUseCase ekgid:top .
ekgid:every a persona:Persona ; rdfs:label \"Every\" .
ekgid:late a persona:Persona ; rdfs:label \"Late\" ;
  persona:involvedInUseCase ekgid:c599 .
",
    );
    for case in 0..600 {
        turtle.push_str(&format!(
            "ekgid:c{case} a uc:UseCase ; rdfs:label \"Case {case:03}\" ; \
             uc:partOf ekgid:top .
ekgid:shared persona:involvedInUseCase ekgid:c{case} .
ekgid:every persona:involvedInUseCase ekgid:c{case} .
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

#[tokio::test]
async fn every_comment_is_shown_as_it_was_written() -> Result<()> {
    let label = "rdfs:label \"Find a berth\"@en";
    let stories = [
        format!(
            "{label} ; rdfs:comment \"First note.\"@en , \"Second note.\"@en \
             , \"Derde noot.\"@nl , \"Fourth note.\""
        ),
        format!(
            "{label} ; rdfs:comment \"\"\"Before:
              - one berth
                - with a crane
              - two berths

              Name: quay
              Depth: 12\"\"\"@en"
        ),
        format!(
            "{label} ; rdfs:comment \"\"\"A text that somebody wrapped in the \
             file, because its lines
              would be too long to read there, is one paragraph on the page of \
             the story.\"\"\"@en"
        ),
        format!(
            "{label} ; rdfs:comment \"Find\"@en , \"Finding a berth takes \
             time.\"@en"
        ),
    ];
    let turtle: String = stories
        .iter()
        .enumerate()
        .map(|(index, states)| {
            format!(
                "ekgid:s{index} a story:Story ; annotation:slug \"s{index}\" \
                 ; story:partOfUseCase ekgid:operations ; {states} .\n"
            )
        })
        .collect();
    let built = harbour(&[("operations/more/use-case.ttl", &turtle)]).await?;
    let main = |route| texts(&page(&built.site(), route), "main").join(" ");
    let notes = main("story/operations/s0");
    for note in ["First note.", "Second note.", "Fourth note."] {
        assert_eq!(notes.matches(note).count(), 1, "{note}: {notes}");
    }
    assert!(!notes.contains("Derde noot."), "{notes}");
    let html = page(&built.site(), "story/operations/s1");
    let lines: Vec<String> = texts(&html, "main p")
        .iter()
        .flat_map(|paragraph| paragraph.lines())
        .map(|line| line.trim_end().to_owned())
        .collect();
    for line in [
        "Before:",
        "- one berth",
        "\u{a0}\u{a0}- with a crane",
        "- two berths",
        "Name: quay",
        "Depth: 12",
    ] {
        assert!(
            lines.iter().any(|found| found == line),
            "{line:?}: {lines:?}"
        );
    }
    let wrapped = main("story/operations/s2");
    assert!(
        wrapped.contains("because its lines would be too long"),
        "{wrapped}"
    );
    let paragraphs = texts(
        &page(&built.site(), "story/operations/s3"),
        "main p",
    );
    assert!(
        paragraphs.iter().any(|found| found == "Find"),
        "{paragraphs:?}"
    );
    Ok(())
}
