//! An overview says what a thing is and what it has to do with others: a
//! sentence for a story, rows that explain each relationship, and badges.
use {
    crate::site_fixture,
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
ekgid:tugs a uc:UseCase ; rdfs:label \"Tugs\" ; uc:partOf ekgid:operations .
ekgid:pilot-person a persona:Persona ; rdfs:label \"Pilot\"@en .
ekgid:officer a persona:Persona ; rdfs:label \"Officer\"@en .
ekgid:quick a outcome:Outcome ; rdfs:label \"Quick departure\"@en ;
  rdfs:comment \"Vessels leave on time.\" .
ekgid:etd a outcome:Outcome ; rdfs:label \"ETD accuracy\"@en .
ekgid:save-fuel a outcome:Outcome ; rdfs:label \"Reduce the fuel used\"@en .
ekgid:rope a data-element:DataElement ; rdfs:label \"Rope\" .
ekgid:tide a data-element:DataElement ; rdfs:label \"Tide\" .
h:my-kind a story:StoryStereoType ; rdfs:label \"Question\" .

ekgid:told a story:Story ; rdfs:label \"Tugs at work\" ;
  story:hasStereoType h:my-kind ;
  story:partOfUseCase ekgid:tugs ; story:playedBy ekgid:officer .
ekgid:marked a story:Story ; rdfs:label \"Tug rota\" ;
  annotation:markdownDescription \"\"\"
    As a **pilot**,
    I want to see the rota.

    It changes every *week*.
    \"\"\" ;
  story:providedBy ekgid:officer ;
  story:partOfUseCase ekgid:tugs .
ekgid:built a story:Story ; rdfs:label \"Find a free tug\"@en ;
  rdfs:comment \"Shows the tugs without work.\" ;
  story:hasStereoType h:Unheard ;
  story:partOfUseCase ekgid:tugs ; story:playedBy ekgid:pilot-person , \
                    ekgid:officer ;
  story:contributesTo ekgid:quick , ekgid:etd , ekgid:save-fuel ;
  story:input [ story:isMandatory true ; data-element:dataElement ekgid:rope ] \
                    ,
    [ data-element:dataElement ekgid:tide ] ;
  story:output [ data-element:dataElement ekgid:rope ] .
ekgid:alone a story:Story ; rdfs:label \"See the tides\" ;
  story:partOfUseCase ekgid:tugs .
ekgid:noun a story:Story ; rdfs:label \"Order history\" ;
  story:partOfUseCase ekgid:tugs ; story:playedBy ekgid:officer .
ekgid:dutch a story:Story ; rdfs:label \"Find een sleepboot\"@nl ;
  story:partOfUseCase ekgid:tugs .
";

#[tokio::test]
async fn a_story_opens_with_its_sentence() -> Result<()> {
    let built = harbour(&[("operations/tugs/use-case.ttl", TUGS)]).await?;
    let site = built.site();
    for (story, sentence) in [
        (
            "tugs-at-work",
            "As an Officer, I want \u{201c}Tugs at work\u{201d}.",
        ),
        ("tug-rota", "I want \u{201c}Tug rota\u{201d}."),
        (
            "find-a-free-tug",
            "As an Officer or a Pilot, I want to find a free tug, so that I \
             can reduce the fuel used and achieve ETD accuracy and quick \
             departure.",
        ),
        ("see-the-tides", "I want to see the tides."),
        (
            "order-history",
            "As an Officer, I want \u{201c}Order history\u{201d}.",
        ),
        (
            "find-een-sleepboot",
            "I want \u{201c}Find een sleepboot\u{201d}.",
        ),
    ] {
        let html = page(&site, &format!("story/tugs/{story}"));
        assert_eq!(texts(&html, "main .ga-sentence"), [sentence]);
        // The page of a section says it too.
        let part = page(&site, &format!("story/tugs/{story}/-/quality"));
        assert!(
            texts(&part, "main p").contains(&sentence.to_owned()),
            "{story}"
        );
    }
    let built_one = page(&site, "story/tugs/find-a-free-tug");
    let links: Vec<_> = all(&built_one, "main .ga-sentence strong a")
        .iter()
        .map(|link| link.value().attr("href").unwrap().to_owned())
        .collect();
    assert_eq!(links.len(), 5, "{links:?}");
    assert!(links.iter().any(|link| link.ends_with("persona/pilot/")));
    // What else is said about it comes after the sentence.
    let content = text(all(&built_one, "main article")[0]);
    let note = content.find("Shows the tugs without work.").unwrap();
    assert!(content.find("As an Officer or a Pilot").unwrap() < note);
    let list = page(&site, "story/planning/list-free-berths");
    assert_eq!(texts(&list, "main .ga-sentence"), [
        "As a Harbour master, I want to list the free berths, so that no \
         vessel waits for a berth."
    ]);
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
    // A list says what a story is in its sentence, never in a comment.
    assert_eq!(row(&element, "Input of"), ["Find a free tug \
                                            Unheard Required \
                                            As an Officer or a \
                                            Pilot, I want to \
                                            find a free tug, \
                                            so that I can \
                                            reduce the fuel \
                                            used and achieve \
                                            ETD accuracy and \
                                            quick departure."]);
    assert_eq!(row(&element, "Identified by"), [
        "urn:uuid:726f7065-0000-7000-8000-00000044a22d"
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
    assert!(index.contains("As an Officer or a Pilot, I want to find"));
    assert!(!index.contains("\u{201c}As a"));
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
    let built = site_fixture::harbour_of_blank_nodes(&[(
        "operations/buoys/use-case.ttl",
        "[] a story:Story ; rdfs:label \"Paint a buoy\" ;
  story:partOfUseCase [ a uc:UseCase ; rdfs:label \"Buoys\" ;
    uc:partOf ekgid:operations ] .
",
    )])
    .await?;
    let site = built.site();
    assert_eq!(
        row(&page(&site, "uc/use-case/buoys"), "Has stories"),
        ["Paint a buoy I want \u{201c}Paint a buoy\u{201d}."]
    );
    assert_eq!(
        texts(&page(&site, "story/buoys/paint-a-buoy"), "h1"),
        ["Paint a buoy"]
    );
    Ok(())
}

#[tokio::test]
async fn a_story_without_a_comment_lacks_nothing() -> Result<()> {
    let built = harbour(&[(
        "operations/tides/use-case.ttl",
        "ekgid:see-tides a story:Story ; annotation:slug \"tides\" ;
  rdfs:label \"See the tides\" ;
  story:partOfUseCase ekgid:operations .
",
    )])
    .await?;
    let site = built.site();
    let story = page(&site, "story/operations/tides");
    assert!(!text(all(&story, "main")[0]).contains("is not described"));
    let quality = page(&site, "story/operations/tides/-/quality");
    assert!(
        !table(&quality)
            .iter()
            .any(|(row, _)| row[0] == "Is described")
    );
    assert!(!issues(&built).contains("story \"See the tides\" is not"));
    Ok(())
}
