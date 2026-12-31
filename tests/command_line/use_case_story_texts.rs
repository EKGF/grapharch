//! What people write about a story reaches its pages as they wrote it, and
//! the sentence made of it stays correct English of a readable length.
use {
    crate::site_fixture,
    anyhow::Result,
    site_fixture::{Built, harbour, page, texts},
};

const THINGS: &str = "ekgid:less a outcome:Outcome ; rdfs:label \"Operational \
                      efficiency\"@en ; annotation:slug \"less\" .
ekgid:operations outcome:hasOutcome ekgid:less .
ekgid:who a persona:Persona ; rdfs:label \"Pilot\"@en ; annotation:slug \
                      \"who\" .
";

/// The harbour with a story of each of `stories`, and what else `more` says.
async fn built(more: &str, stories: &[String]) -> Result<Built> {
    let mut turtle = format!("{THINGS}{more}");
    for (index, states) in stories.iter().enumerate() {
        turtle.push_str(&format!(
            "ekgid:s{index} a story:Story ; annotation:slug \"s{index}\" ; \
             story:partOfUseCase ekgid:operations ; story:playedBy ekgid:who \
             ; {states} .\n"
        ));
    }
    harbour(&[("operations/more/use-case.ttl", &turtle)]).await
}

fn sentence(built: &Built, index: usize) -> String {
    let story = page(
        &built.site(),
        &format!("story/operations/s{index}"),
    );
    texts(&story, ".ga-sentence").join(" ")
}

fn main(built: &Built, route: &str) -> String {
    texts(&page(&built.site(), route), "main").join(" ")
}

fn issues(built: &Built) -> Result<String> {
    let html =
        std::fs::read_to_string(built.site().join("quality-issues.html"))?;
    Ok(texts(&scraper::Html::parse_document(&html), "body").join(" "))
}

fn adds(contributions: &str) -> String {
    format!(
        "rdfs:label \"Find a berth\"@en ; story:outcomeContribution \
         {contributions}"
    )
}

/// What stories say, and how their sentences end.
fn wrong(built: &Built, ends: &[(String, &str)]) -> Vec<String> {
    ends.iter()
        .enumerate()
        .filter_map(|(index, (_, end))| {
            let found = sentence(built, index);
            (!found.ends_with(end)).then(|| format!("{index}: {found}"))
        })
        .collect()
}

#[tokio::test]
async fn a_phrase_is_part_of_its_sentence() -> Result<()> {
    let phrase = |words: &str| {
        adds(&format!(
            "[ outcome:targetOutcome ekgid:less ; outcome:soThat {words} ]"
        ))
    };
    let named = " (Operational efficiency).";
    let cases = [
        (
            phrase("\"We spend less time\"@en"),
            "so that we spend less time",
        ),
        (
            phrase("\"Customers wait less\""),
            "so that customers wait less",
        ),
        (
            phrase("\"Vessels leave on time\"@en"),
            "so that vessels leave on time",
        ),
        (
            phrase("\"Employees are happy\"@en"),
            "so that employees are happy",
        ),
        (
            phrase("\"Rotterdam has less traffic\"@en"),
            "so that Rotterdam has less traffic",
        ),
        (
            phrase("\"KYC analysts wait less\"@en"),
            "so that KYC analysts wait less",
        ),
        (
            phrase("\"US customers wait less\"@en"),
            "so that US customers wait less",
        ),
        (
            phrase("\"Mark has less work\"@en"),
            "so that Mark has less work",
        ),
        (phrase("\"I can go\"@en"), "so that I can go"),
        (
            phrase("\"we save fuel, crew, etc.\"@en"),
            "so that we save fuel, crew, etc.",
        ),
        (
            adds(
                "[ outcome:targetOutcome ekgid:less ; outcome:soThat \"we \
                 go\"@en ] , [ outcome:targetOutcome ekgid:less ; \
                 outcome:soThat \"wij gaan\"@nl ]",
            ),
            "so that we go",
        ),
    ];
    let stories: Vec<String> =
        cases.iter().map(|(states, _)| states.clone()).collect();
    let built = built("", &stories).await?;
    let found: Vec<String> = cases
        .iter()
        .enumerate()
        .filter_map(|(index, (_, end))| {
            let found = sentence(&built, index);
            (!found.ends_with(&format!("{end}{named}")))
                .then(|| format!("{index}: {found}"))
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
    let issues = issues(&built)?;
    assert_eq!(
        issues.matches("with a capital").count(),
        4,
        "{issues}"
    );
    assert!(
        issues.contains(
            "starts its phrase \"We spend less time\" with a capital"
        ),
        "{issues}"
    );
    assert!(!issues.contains("with a full stop"), "{issues}");
    Ok(())
}

#[tokio::test]
async fn a_label_that_may_not_fit_has_the_neutral_form() -> Result<()> {
    let more = "ekgid:better a outcome:Outcome ; rdfs:label \"Better.\"@en .
ekgid:us a outcome:Outcome ; rdfs:label \"Growth in the U.S.\"@en .
ekgid:proud a outcome:Outcome ; rdfs:label \"Products we are proud of\"@en .
ekgid:happy a outcome:Outcome ; rdfs:label \"Employees are happy\"@en .
ekgid:operations outcome:hasOutcome ekgid:better , ekgid:us , ekgid:proud , \
                ekgid:happy .
";
    let aim = |outcome: &str| {
        format!(
            "rdfs:label \"Find a berth\"@en ; story:contributesTo {outcome}"
        )
    };
    let label = |label: &str| {
        format!("rdfs:label \"{label}\"@en ; story:contributesTo ekgid:less")
    };
    let cases = [
        (
            aim("ekgid:better"),
            "so that it contributes to Better.",
        ),
        (
            aim("ekgid:us"),
            "so that I can achieve growth in the U.S.",
        ),
        (
            aim("ekgid:proud"),
            "so that it contributes to Products we are proud of.",
        ),
        (aim("ekgid:happy"), "so that employees are happy."),
        (
            label("Sell side analysis"),
            "I want “Sell side analysis”, so that I can achieve operational \
             efficiency.",
        ),
        (
            label("Know how transfer"),
            "I want “Know how transfer”, so that I can achieve operational \
             efficiency.",
        ),
        (
            label("Submit button"),
            "I want “Submit button”, so that I can achieve operational \
             efficiency.",
        ),
        (
            label("Access control."),
            "I want “Access control”, so that I can achieve operational \
             efficiency.",
        ),
        (
            label("Know how to dock"),
            "I want to know how to dock, so that I can achieve operational \
             efficiency.",
        ),
    ];
    let stories: Vec<String> =
        cases.iter().map(|(states, _)| states.clone()).collect();
    let built = built(more, &stories).await?;
    let wrong = wrong(&built, &cases);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

#[tokio::test]
async fn an_outcome_is_unrelated_only_when_every_use_case_above_is_known()
-> Result<()> {
    let more = "ekgid:far a outcome:Outcome ; rdfs:label \"Far\"@en .
ekgid:child a uc:UseCase ; rdfs:label \"Child\" ; uc:partOf h:not-collected .
ekgid:known a uc:UseCase ; rdfs:label \"Known\" .
";
    let part = |label: &str, case: &str| {
        format!(
            "rdfs:label \"{label}\" ; story:contributesTo ekgid:far ; \
             story:partOfUseCase {case}"
        )
    };
    let mut turtle = format!("{THINGS}{more}");
    for (index, states) in [
        part("Find below", "ekgid:child"),
        part("Find beside", "ekgid:known , h:nowhere"),
        part("Find known", "ekgid:known"),
    ]
    .iter()
    .enumerate()
    {
        turtle.push_str(&format!(
            "ekgid:u{index} a story:Story ; story:playedBy ekgid:who ; \
             {states} .\n"
        ));
    }
    turtle.push_str(
        "ekgid:u9 a story:Story ; story:playedBy ekgid:who ; rdfs:label \
         \"Find alone\" ; story:contributesTo ekgid:far .\n",
    );
    let built = harbour(&[("operations/more/use-case.ttl", &turtle)]).await?;
    let issues = issues(&built)?;
    for (label, reported) in [
        ("Find below", false),
        ("Find beside", false),
        ("Find alone", false),
        ("Find known", true),
    ] {
        assert_eq!(
            issues.contains(&format!("story \"{label}\" contributes to")),
            reported,
            "{label}: {issues}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_row_of_an_outcome_has_all_that_the_story_says_once() -> Result<()>
{
    let first = adds(
        "[ outcome:targetOutcome ekgid:less ; outcome:soThat \"we wait \
         less\"@en ; outcome:contributionDescription \"The tide tables say \
         when.\"@en ]",
    );
    let turtle = format!(
        "{THINGS}ekgid:s0 a story:Story ; annotation:slug \"s0\" ; \
         story:partOfUseCase ekgid:operations ; story:playedBy ekgid:who ; \
         {first} .\n"
    );
    let again = "ekgid:s0 story:outcomeContribution [ outcome:targetOutcome \
                 ekgid:less ; outcome:soThat \"we wait less\"@en ] .\n";
    let built = harbour(&[
        ("operations/more/use-case.ttl", &turtle),
        ("operations/again/use-case.ttl", again),
    ])
    .await?;
    let found = main(&built, "story/operations/s0");
    assert_eq!(
        found.matches("So that we wait less.").count(),
        1,
        "{found}"
    );
    assert!(
        found.contains("So that we wait less. The tide tables say when."),
        "{found}"
    );
    Ok(())
}

#[tokio::test]
async fn a_very_long_text_is_shortened_and_once_in_full() -> Result<()> {
    let phrase = format!("we wait {}less", "a little ".repeat(200));
    let label = format!("Find {}berths", "many ".repeat(200));
    let huge = "we go far ".repeat(30_000);
    let contributes = |words: &str| {
        format!(
            "story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
             outcome:soThat \"{words}\"@en ]"
        )
    };
    let stories = [
        format!(
            "rdfs:label \"Find a berth\"@en ; {}",
            contributes(&phrase)
        ),
        format!("rdfs:label \"{label}\"@en ; story:contributesTo ekgid:less"),
        format!(
            "rdfs:label \"Find a far berth\"@en ; {}",
            contributes(&huge)
        ),
    ];
    let built = built("", &stories).await?;
    for index in 0..3 {
        let sentence = sentence(&built, index);
        assert!(sentence.contains("… (shortened)"), "{sentence}");
        assert!(sentence.chars().count() < 700, "{sentence}");
    }
    let once = main(&built, "story/operations/s0");
    assert_eq!(once.matches(&phrase).count(), 1, "{once}");
    let named = main(&built, "story/operations/s1");
    assert_eq!(named.matches(&label).count(), 1, "{named}");
    let huge = main(&built, "story/operations/s2");
    assert!(huge.contains("too long for this page"), "{huge}");
    for route in [
        "outcome/less",
        "outcome/less/-/stories",
        "story/operations/s2",
    ] {
        let length = main(&built, route).chars().count();
        assert!(length < 20_000, "{route}: {length}");
    }
    assert!(issues(&built)?.chars().count() < 30_000);
    Ok(())
}

#[tokio::test]
async fn many_contributions_of_one_story_are_read_once() -> Result<()> {
    let mut more = String::new();
    let mut links = Vec::new();
    for index in 0..300 {
        more.push_str(&format!(
            "ekgid:q{index} a outcome:Outcome ; rdfs:label \"Goal \
             {index}\"@en ; annotation:slug \"q{index}\" . ekgid:operations \
             outcome:hasOutcome ekgid:q{index} .\n"
        ));
        links.push(format!(
            "[ outcome:targetOutcome ekgid:q{index} ; outcome:soThat \"we go \
             {index}\"@en ]"
        ));
    }
    let built = built(&more, &[adds(&links.join(" , "))]).await?;
    let sentence = sentence(&built, 0);
    assert!(
        sentence.ends_with("and that it contributes to 288 more outcomes."),
        "{sentence}"
    );
    Ok(())
}
