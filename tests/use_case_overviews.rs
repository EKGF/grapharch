//! An overview says what a thing is and what it has to do with others: a
//! sentence for a story, rows that explain each relationship, and badges.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    scraper::{ElementRef, Html, Selector},
    site_fixture::{Built, harbour, page, table, texts},
};

fn all<'a>(html: &'a Html, selector: &str) -> Vec<ElementRef<'a>> {
    html.select(&Selector::parse(selector).unwrap()).collect()
}

fn text(element: ElementRef<'_>) -> String {
    element
        .text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Each row of an overview: its name, its meaning and its things.
fn rows(html: &Html) -> Vec<(String, String, Vec<String>)> {
    let things = Selector::parse("ul > li").unwrap();
    all(html, ".ga-relations > ul > li")
        .into_iter()
        .map(|row| {
            let one = |name: &str| {
                row.child_elements()
                    .find(|child| child.value().name() == name)
                    .map(text)
                    .unwrap_or_default()
            };
            (
                one("strong"),
                one("em"),
                row.select(&things).map(text).collect(),
            )
        })
        .collect()
}

fn row(html: &Html, name: &str) -> Vec<String> {
    rows(html)
        .into_iter()
        .find(|(found, ..)| found == name)
        .map(|(.., things)| things)
        .unwrap_or_default()
}

fn issues(built: &Built) -> String {
    let html =
        std::fs::read_to_string(built.site().join("quality-issues.html"))
            .unwrap();
    texts(&Html::parse_document(&html), "body").join(" ")
}

const TUGS: &str = "
h:tugs a uc:UseCase ; rdfs:label \"Tugs\" ; uc:partOf h:operations .
h:pilot-person a persona:Persona ; rdfs:label \"Pilot\"@en .
h:officer a persona:Persona ; rdfs:label \"Officer\"@en .
h:quick a outcome:Outcome ; rdfs:label \"Quick departure\"@en ;
  rdfs:comment \"Vessels leave on time.\" .
h:etd a outcome:Outcome ; rdfs:label \"ETD accuracy\"@en .
h:save-fuel a outcome:Outcome ; rdfs:label \"Reduce the fuel used\"@en .
h:rope a concept:DataElementConcept ; rdfs:label \"Rope\" .
h:tide a concept:DataElementConcept ; rdfs:label \"Tide\" .
h:my-kind a story:StoryStereoType ; rdfs:label \"Question\" .

h:told a story:Story ; rdfs:label \"Tugs at work\" ;
  rdfs:comment \"As an officer, I want to know which tugs work, so that I can \
                    send one.\" ;
  story:hasStereoType h:my-kind ;
  story:partOfUseCase h:tugs ; story:playedBy h:officer .
h:marked a story:Story ; rdfs:label \"Tug rota\" ;
  annotation:markdownDescription \"\"\"
    As a **pilot**,
    I want to see the rota.

    It changes every *week*.
    \"\"\" ;
  story:providedBy h:officer ;
  story:partOfUseCase h:tugs .
h:built a story:Story ; rdfs:label \"Find a free tug\"@en ;
  rdfs:comment \"Shows the tugs without work.\" ;
  story:hasStereoType h:Unheard ;
  story:partOfUseCase h:tugs ; story:playedBy h:pilot-person , h:officer ;
  story:contributesTo h:quick , h:etd , h:save-fuel ;
  story:hasInputConcept [ story:isMandatory true ; concept:hasConcept h:rope ] \
                    ,
    [ concept:hasConcept h:tide ] ;
  story:hasOutputConcept [ concept:hasConcept h:rope ] .
h:alone a story:Story ; rdfs:label \"See the tides\" ;
  story:partOfUseCase h:tugs .
h:noun a story:Story ; rdfs:label \"Order history\" ;
  story:partOfUseCase h:tugs ; story:playedBy h:officer .
h:dutch a story:Story ; rdfs:label \"Find een sleepboot\"@nl ;
  story:partOfUseCase h:tugs .
";

#[tokio::test]
async fn a_story_opens_with_a_sentence_when_it_is_surely_right() -> Result<()> {
    let built = harbour(&[("operations/tugs/use-case.ttl", TUGS)]).await?;
    let site = built.site();
    let quote = |story: &str| {
        all(
            &page(&site, &format!("story/tugs/{story}")),
            "main .ga-sentence",
        )
        .into_iter()
        .map(text)
        .collect::<Vec<_>>()
    };
    // What the author wrote is used as it is, and shown once.
    let told = page(&site, "story/tugs/tugs-at-work");
    let sentence = "As an officer, I want to know which tugs work, so that I \
                    can send one.";
    assert_eq!(texts(&told, "main .ga-sentence"), [sentence]);
    assert_eq!(
        text(all(&told, "main")[0]).matches(sentence).count(),
        1
    );
    // The persona it names is a link, and the words are the author's.
    let links = |html: &Html| {
        all(html, "main .ga-sentence a")
            .into_iter()
            .map(|link| {
                (
                    text(link),
                    link.value().attr("href").unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let to_persona = links(&told);
    assert_eq!(to_persona.len(), 1, "{to_persona:?}");
    assert_eq!(to_persona[0].0, "officer");
    assert!(to_persona[0].1.ends_with("persona/officer/"));
    let marked = page(&site, "story/tugs/tug-rota");
    // It names no persona that the story has.
    assert!(links(&marked).is_empty());
    assert_eq!(quote("tug-rota"), [
        "As a pilot, I want to see the rota."
    ]);
    assert_eq!(texts(&marked, "main .ga-sentence strong"), [
        "pilot"
    ]);
    assert!(
        texts(&marked, "main p").contains(&"It changes every week.".to_owned())
    );
    let built_one = page(&site, "story/tugs/find-a-free-tug");
    assert_eq!(texts(&built_one, "main .ga-sentence"), [
        "As an Officer or a Pilot, I want to find a free tug, so that I can \
         reduce the fuel used and achieve ETD accuracy and quick departure."
    ]);
    let links: Vec<_> = all(&built_one, "main .ga-sentence strong a")
        .iter()
        .map(|link| link.value().attr("href").unwrap().to_owned())
        .collect();
    assert_eq!(links.len(), 5, "{links:?}");
    assert!(links.iter().any(|link| link.ends_with("persona/pilot/")));
    // Its description stays beneath the title.
    assert!(
        texts(&built_one, "main p")
            .contains(&"Shows the tugs without work.".to_owned())
    );
    // Nothing takes the place of what is missing.
    assert_eq!(quote("see-the-tides"), [
        "I want to see the tides."
    ]);
    for none in ["order-history", "find-een-sleepboot"] {
        assert!(quote(none).is_empty(), "{none}");
    }
    // Its outcome says that nothing happens, which nobody achieves: the
    // sentence leaves it out, and a row has it.
    let list = page(&site, "story/planning/list-free-berths");
    assert_eq!(texts(&list, "main .ga-sentence"), [
        "As a Harbour master, I want to list the free berths."
    ]);
    assert_eq!(row(&list, "Contributes to"), [
        "No vessel waits for a berth"
    ]);
    // The page of a section still says what the story is.
    let part = page(&site, "story/tugs/tugs-at-work/-/personas");
    assert!(texts(&part, "main p").contains(&sentence.to_owned()));
    Ok(())
}

#[tokio::test]
async fn overviews_explain_each_relationship() -> Result<()> {
    let built = harbour(&[("operations/tugs/use-case.ttl", TUGS)]).await?;
    let site = built.site();
    let story = page(&site, "story/tugs/find-a-free-tug");
    assert_eq!(
        rows(&story)
            .iter()
            .map(|(name, ..)| name.as_str())
            .collect::<Vec<_>>(),
        [
            "Performed by",
            "Part of",
            "Contributes to",
            "Takes",
            "Returns"
        ]
    );
    for (name, means, things) in rows(&story) {
        assert!(means.ends_with('.'), "{name}: {means}");
        assert!(!things.is_empty(), "{name}");
    }
    assert_eq!(row(&story, "Performed by"), ["Officer", "Pilot"]);
    assert_eq!(row(&story, "Takes"), [
        "Rope Required",
        "Tide Optional"
    ]);
    assert!(
        row(&story, "Contributes to")
            .contains(&"Quick departure Vessels leave on time.".into())
    );
    assert!(
        !texts(&story, "main strong")
            .iter()
            .any(|label| label == "Status" || label == "Kind")
    );

    let element = page(&site, "data-element/rope");
    assert_eq!(row(&element, "Input of"), ["Find a free tug \
                                            Unheard Required \
                                            Shows the tugs \
                                            without work."]);
    assert_eq!(row(&element, "Identified by"), [
        "https://harbour.example/id/rope"
    ]);
    let persona = page(&site, "persona/pilot");
    assert!(
        row(&persona, "Wants to achieve")
            .contains(&"ETD accuracy Through Find a free tug".to_owned()),
        "{:?}",
        rows(&persona)
    );
    let outcome = page(&site, "outcome/quick-departure");
    assert_eq!(row(&outcome, "Aim of"), [
        "Tugs Through Find a free tug"
    ]);
    // A list with more than a few leads to all of them.
    let tugs = page(&site, "uc/use-case/tugs");
    let stories = row(&tugs, "Has stories");
    assert_eq!(stories.len(), 5, "{stories:?}");
    assert_eq!(stories[4], "All 6");
    assert!(all(&tugs, ".ga-relations a").iter().any(|link| {
        text(*link) == "All 6" &&
            link.value().attr("href").unwrap().ends_with("-/stories/")
    }));
    assert_eq!(row(&tugs, "Works with"), [
        "Rope Input of Find a free tug (required) · Output of Find a free tug",
        "Tide Input of Find a free tug (optional)",
    ]);
    // Things of any kind say which kind they are.
    let rota = page(&site, "story/tugs/tug-rota");
    assert_eq!(row(&rota, "Provided by"), ["Officer Persona"]);
    // Search has the words of the rows, and none of their markup.
    let index = std::fs::read_to_string(site.join("search-index.json"))?;
    assert!(
        index.contains("Performed by The persona who wants what this story"),
        "the rows are not searchable"
    );
    assert!(!index.contains("\\\"kind\\\":\\\"relations"));
    assert!(!index.contains("\\\"kind\\\":\\\"sentence"));
    assert!(!index.contains(['\u{201c}', '\u{201d}']));
    Ok(())
}

#[tokio::test]
async fn badges_say_the_stereotype_and_the_state() -> Result<()> {
    let built = harbour(&[
        ("operations/tugs/use-case.ttl", TUGS),
        (
            "reference/lifecycle.ttl",
            "h:design lifecycle:phase h:early . h:pilot lifecycle:phase \
             h:trial .
h:early rdfs:label \"Early\" . h:trial rdfs:label \"Trial\" .
",
        ),
    ])
    .await?;
    let site = built.site();
    let badges = |route: &str| texts(&page(&site, route), "h1 ~ .title-badge");
    assert_eq!(badges("story/tugs/tugs-at-work"), ["Question"]);
    assert_eq!(badges("story/tugs/tug-rota"), ["Story"]);
    assert_eq!(badges("uc/area/operations"), ["Area"]);
    // The state is on every page of the thing, and names the phase that
    // its colour stands for.
    for route in ["uc/area/berths", "uc/area/berths/-/outcomes"] {
        assert_eq!(
            badges(route),
            ["Area", "Pilot Trial phase"],
            "{route}"
        );
        assert_eq!(
            all(&page(&site, route), ".title-state.title-phase-2").len(),
            1
        );
    }
    // A file of story stereotypes counts wherever it is; only one that
    // nobody describes is reported, not a story without one.
    let text = issues(&built);
    assert!(
        text.contains(
            "1 story has the stereotype https://harbour.example/id/Unheard, \
             which no collected file describes"
        ),
        "{text}"
    );
    let listed = page(&site, "uc/use-case/tugs/-/stories");
    assert_eq!(texts(&listed, "main th")[..2], [
        "Story",
        "Stereotype"
    ]);
    let listed = page(&site, "uc/service/planning/-/stories");
    assert!(!texts(&listed, "main th").contains(&"Stereotype".to_owned()));
    Ok(())
}

#[tokio::test]
async fn a_state_without_a_phase_has_no_colour() -> Result<()> {
    let built = harbour(&[(
        "reference/kinds.ttl",
        "h:elsewhere a story:StoryStereoType ; rdfs:label \"Elsewhere\" .
",
    )])
    .await?;
    let berths = page(&built.site(), "uc/area/berths");
    assert_eq!(texts(&berths, ".title-state"), ["Pilot"]);
    assert!(all(&berths, "[class*=title-phase]").is_empty());
    // The file of stereotypes belongs to the use cases.
    let dataset = page(&built.site(), "data/datasets/use-cases");
    assert!(
        table(&dataset)
            .iter()
            .any(|(row, _)| row[0] == "reference/kinds.ttl")
    );
    Ok(())
}

#[tokio::test]
async fn a_section_shows_what_the_use_cases_beneath_have() -> Result<()> {
    let built = harbour(&[]).await?;
    let site = built.site();
    let stories = page(&site, "uc/area/operations/-/stories");
    assert_eq!(texts(&stories, "main h3"), [
        "From the use cases beneath it"
    ]);
    assert!(
        texts(&stories, "main p")
            .contains(&"This use case has none itself.".to_owned())
    );
    let listed: Vec<Vec<String>> = table(&stories)
        .into_iter()
        .map(|(row, _)| row[..2].to_vec())
        .collect();
    assert_eq!(listed, [["Move a vessel", "Berth management"], [
        "List the free berths",
        "Berth planning"
    ],]);
    // The rail counts what the use case has itself.
    assert!(texts(&stories, ".page-rail a").contains(&"Stories 0".to_owned()));
    // What it has itself comes first, and is not listed again.
    let berths = page(&site, "uc/area/berths/-/outcomes");
    assert_eq!(table(&berths).len(), 1);
    assert!(texts(&berths, "main h3").is_empty());
    // A persona through a story, and every section says what it lists.
    let personas = page(
        &site,
        "outcome/no-vessel-waits-for-a-berth/-/personas",
    );
    assert_eq!(table(&personas)[0].0, [
        "Harbour master",
        "Decides where each vessel lies.",
        "List the free berths"
    ]);
    assert!(texts(&personas, "main h2 + p")[0].starts_with("Who the stories"));
    let elements = page(&site, "persona/harbour-master/-/data-elements");
    assert_eq!(
        table(&elements)
            .into_iter()
            .map(|(row, _)| row[2].clone())
            .collect::<Vec<_>>(),
        [
            "List the free berths (output)",
            "List the free berths (required input)"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn a_use_case_and_a_story_without_an_iri_have_a_page() -> Result<()> {
    let built = harbour(&[(
        "operations/buoys/use-case.ttl",
        "[] a story:Story ; rdfs:label \"Paint a buoy\" ;
  story:partOfUseCase [ a uc:UseCase ; rdfs:label \"Buoys\" ;
    uc:partOf h:operations ] .
",
    )])
    .await?;
    let site = built.site();
    assert_eq!(
        row(&page(&site, "uc/use-case/buoys"), "Has stories"),
        ["Paint a buoy"]
    );
    assert_eq!(
        texts(&page(&site, "story/buoys/paint-a-buoy"), "h1"),
        ["Paint a buoy"]
    );
    Ok(())
}

#[tokio::test]
async fn the_sentence_an_author_wrote_is_a_description() -> Result<()> {
    let told = "As a pilot, I want to see the tides.";
    // The slug, the label and what else is stated; whether a line on the
    // page, and the checks, say that the story is not described.
    let cases = [
        (
            "in-markdown",
            "Tides one",
            format!("annotation:markdownDescription \"{told}\"@en"),
            false,
            false,
        ),
        (
            "in-plain",
            "Tides two",
            format!("rdfs:comment \"{told}\""),
            false,
            false,
        ),
        (
            "beside-a-reminder",
            "Tides three",
            format!(
                "<http://purl.org/dc/terms/description> \"TODO\" ; \
                 rdfs:comment \"{told}\" ; skos:definition \"TODO\""
            ),
            false,
            false,
        ),
        (
            "built",
            "See the tides",
            "a story:Story".to_owned(),
            false,
            true,
        ),
        (
            "neither",
            "Tides four",
            "a story:Story".to_owned(),
            true,
            true,
        ),
    ];
    let turtle: String = cases
        .iter()
        .map(|(slug, label, stated, ..)| {
            format!(
                "h:{slug} a story:Story ; annotation:slug \"{slug}\" ; \
                 rdfs:label \"{label}\" ; story:partOfUseCase h:operations ; \
                 {stated} .\n"
            )
        })
        .collect();
    let turtle = format!(
        "@prefix skos: <http://www.w3.org/2004/02/skos/core#> .\n{turtle}"
    );
    let built = harbour(&[("operations/tides/use-case.ttl", &turtle)]).await?;
    let site = built.site();
    let issues = issues(&built);
    for (slug, label, _, line, missing) in &cases {
        let story = page(&site, &format!("story/operations/{slug}"));
        assert_eq!(
            texts(&story, "main p")
                .contains(&"This story is not described.".to_owned()),
            *line,
            "{slug}: the line"
        );
        assert_eq!(
            texts(&story, ".ga-sentence").is_empty(),
            *slug == "neither",
            "{slug}: the sentence"
        );
        let quality = page(
            &site,
            &format!("story/operations/{slug}/-/quality"),
        );
        let check = table(&quality)
            .into_iter()
            .map(|(row, _)| row.join(" "))
            .find(|row| row.contains("Is described"))
            .unwrap();
        assert_eq!(check.contains("0/1"), *missing, "{slug}: {check}");
        assert_eq!(
            issues.contains(&format!("story \"{label}\" is not described")),
            *missing,
            "{slug}: the issue"
        );
    }
    Ok(())
}
