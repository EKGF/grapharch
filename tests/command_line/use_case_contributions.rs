//! A story says what it adds to an outcome in its own words, or names the
//! outcome alone.
use {
    crate::site_fixture,
    anyhow::Result,
    site_fixture::{harbour, page, texts},
};

const THINGS: &str = "ekgid:less a outcome:Outcome ; rdfs:label \"Operational \
                      efficiency\"@en ; annotation:slug \"less\" .
ekgid:trust a outcome:Outcome ; rdfs:label \"Customer trust\"@en ; \
                      annotation:slug \"trust\" .
ekgid:operations outcome:hasOutcome ekgid:less , ekgid:trust .
ekgid:who a persona:Persona ; rdfs:label \"Pilot\"@en ; annotation:slug \
                      \"who\" .
";

const WANTED: &str = "As a Pilot, I want to find a berth";

/// What a story says of its outcomes, and how its sentence goes on.
const CASES: &[(&str, &str)] = &[
    (
        "story:contributesTo ekgid:less",
        ", so that I can achieve operational efficiency.",
    ),
    (
        "story:outcomeContribution [ outcome:targetOutcome ekgid:less ]",
        ", so that I can achieve operational efficiency.",
    ),
    (
        "story:outcomeContribution [ a outcome:OutcomeContribution ; \
         outcome:targetOutcome ekgid:less ; outcome:soThat \"we wait \
         less\"@en ]",
        ", so that we wait less (Operational efficiency).",
    ),
    // An outcome that is stated in both ways is there once.
    (
        "story:contributesTo ekgid:less ; story:outcomeContribution [ \
         outcome:targetOutcome ekgid:less ; outcome:soThat \"we wait less\" ]",
        ", so that we wait less (Operational efficiency).",
    ),
    (
        "story:outcomeContribution h:named",
        ", so that ships leave on time (Customer trust).",
    ),
    (
        "story:contributesTo ekgid:trust ; story:outcomeContribution [ \
         outcome:targetOutcome ekgid:less ; outcome:soThat \"we wait \
         less\"@en ]",
        ", so that we wait less (Operational efficiency), and that I can \
         achieve customer trust.",
    ),
    (
        "story:outcomeContribution h:named , [ outcome:targetOutcome \
         ekgid:less ; outcome:soThat \"we wait less\"@en ]",
        ", so that we wait less (Operational efficiency), and that ships \
         leave on time (Customer trust).",
    ),
    // The language is chosen as that of a label.
    (
        "story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
         outcome:soThat \"we wachten minder\"@nl , \"we wait less\"@en ]",
        ", so that we wait less (Operational efficiency).",
    ),
    (
        "story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
         outcome:soThat \"we wachten minder\"@nl ]",
        ", so that “we wachten minder” (Operational efficiency).",
    ),
    (
        "story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
         outcome:soThat \"So that we wait less.\"@en ]",
        ", so that we wait less (Operational efficiency).",
    ),
    (
        "story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
         outcome:soThat \" \"@en ]",
        ", so that I can achieve operational efficiency.",
    ),
    (
        "story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
         outcome:soThat \"we <b>wait</b> *less* | [x](y)\"@en ]",
        ", so that we <b>wait</b> *less* | [x](y) (Operational efficiency).",
    ),
    (
        "story:outcomeContribution [ outcome:soThat \"no one\" ]",
        ".",
    ),
];

#[tokio::test]
async fn the_sentence_has_the_words_of_the_contribution() -> Result<()> {
    let mut turtle = format!(
        "{THINGS}h:named outcome:targetOutcome ekgid:trust ; outcome:soThat \
         \"ships leave on time\"@en .\n"
    );
    for (index, (states, _)) in CASES.iter().enumerate() {
        turtle.push_str(&format!(
            "ekgid:s{index} a story:Story ; annotation:slug \"s{index}\" ; \
             rdfs:label \"Find a berth\"@en ;
  story:partOfUseCase ekgid:operations ; story:playedBy ekgid:who ;
  {states} .\n"
        ));
    }
    let built = harbour(&[("operations/more/use-case.ttl", &turtle)]).await?;
    let site = built.site();
    let mut wrong = Vec::new();
    for (index, (_, rest)) in CASES.iter().enumerate() {
        let story = page(&site, &format!("story/operations/s{index}"));
        let found = texts(&story, ".ga-sentence");
        let links = texts(&story, ".ga-sentence strong a").len();
        let named = 1 + ["perational efficiency", "ustomer trust"]
            .iter()
            .filter(|name| rest.contains(*name))
            .count();
        if found != [format!("{WANTED}{rest}")] || links != named {
            wrong.push(format!("{index}: {found:?}, {links}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

#[tokio::test]
async fn pages_and_lists_know_the_outcome_of_a_contribution() -> Result<()> {
    let built = harbour(&[(
        "operations/more/use-case.ttl",
        &format!(
            "{THINGS}ekgid:s a story:Story ; annotation:slug \"s\" ; \
             rdfs:label \"Find a berth\"@en ;
  story:partOfUseCase ekgid:operations ; story:playedBy ekgid:who ;
  story:contributesTo ekgid:trust ;
  story:outcomeContribution [ outcome:targetOutcome ekgid:less ; \
             outcome:soThat \"we wait less\"@en ] , [ outcome:targetOutcome \
             ekgid:trust ;
    outcome:contributionDescription \"Nobody waits in vain.\"@en ] .\n"
        ),
    )])
    .await?;
    let site = built.site();
    let story = texts(&page(&site, "story/operations/s"), "main").join(" ");
    for words in ["So that we wait less.", "Nobody waits in vain."] {
        assert!(story.contains(words), "{words}: {story}");
    }
    let sentence = "As a Pilot, I want to find a berth, so that we wait less \
                    (Operational efficiency), and that I can achieve customer \
                    trust.";
    for route in ["outcome/less", "persona/who"] {
        let found = texts(&page(&site, route), "main").join(" ");
        assert_eq!(
            found.matches(sentence).count(),
            1,
            "{route}: {found}"
        );
    }
    let persona = texts(&page(&site, "persona/who"), "main").join(" ");
    assert!(persona.contains("Customer trust"), "{persona}");
    Ok(())
}

#[tokio::test]
async fn an_unclear_contribution_is_reported() -> Result<()> {
    let contributions = [
        "outcome:targetOutcome ekgid:less ; outcome:soThat \"we wait \
         less\"@en , \"we wachten minder\"@nl",
        "outcome:targetOutcome ekgid:less ; outcome:soThat \"so that we rest\"",
        "outcome:targetOutcome ekgid:less ; outcome:soThat \"we rest.\"",
        "outcome:targetOutcome ekgid:less ; outcome:soThat \"\"",
        "outcome:targetOutcome ekgid:less ; outcome:soThat \"we rest\"@en , \
         \"we sleep\"@en",
        "outcome:soThat \"we rest\"",
        "outcome:targetOutcome ekgid:less , ekgid:trust",
    ];
    let mut turtle = THINGS.to_owned();
    for (index, states) in contributions.iter().enumerate() {
        turtle.push_str(&format!(
            "ekgid:s{index} a story:Story ; annotation:slug \"s{index}\" ; \
             rdfs:label \"Find berth {index}\" ;
  story:partOfUseCase ekgid:operations ; story:playedBy ekgid:who ;
  story:outcomeContribution [ {states} ] .\n"
        ));
    }
    let built = harbour(&[("operations/more/use-case.ttl", &turtle)]).await?;
    let issues =
        std::fs::read_to_string(built.site().join("quality-issues.html"))?;
    let issues =
        texts(&scraper::Html::parse_document(&issues), "body").join(" ");
    assert!(
        !issues.contains("a contribution of story \"Find berth 0\""),
        "{issues}"
    );
    for (index, what) in [
        (
            1,
            "starts its phrase \"so that we rest\" with \"so that\"",
        ),
        (2, "ends its phrase \"we rest.\" with a full stop"),
        (3, "has a phrase without words"),
        (4, "has several phrases in \"en\""),
        (5, "names 0 outcomes instead of one"),
        (6, "names 2 outcomes instead of one"),
    ] {
        let reported =
            format!("a contribution of story \"Find berth {index}\" {what}");
        assert!(issues.contains(&reported), "{reported}: {issues}");
    }
    Ok(())
}
