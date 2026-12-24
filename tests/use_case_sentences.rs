//! The sentence built for a story: rather none than a wrong one.
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    site_fixture::{harbour, page, texts},
};

/// The label of a story, its persona and its outcome, and the sentence.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
);

const CASES: &[Case] = &[
    // The label.
    (
        "Find a berth",
        "Pilot",
        "",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Start the engine",
        "Pilot",
        "",
        Some("As a Pilot, I want to start the engine."),
    ),
    ("Show me the free berths", "Pilot", "", None),
    ("Give me an overview", "Pilot", "", None),
    ("Find your berth", "Pilot", "", None),
    ("Access control", "Pilot", "", None),
    ("Route planning", "Pilot", "", None),
    ("Start date", "Pilot", "", None),
    ("Spot prices", "Pilot", "", None),
    ("Edit history", "Pilot", "", None),
    ("Read access", "Pilot", "", None),
    ("Help desk", "Pilot", "", None),
    ("Store locations", "Pilot", "", None),
    ("Share prices", "Pilot", "", None),
    ("Set of berths", "Pilot", "", None),
    ("Use cases", "Pilot", "", None),
    ("Merge requests", "Pilot", "", None),
    ("GET request", "Pilot", "", None),
    ("FIND FREE BERTHS", "Pilot", "", None),
    ("Track & trace a vessel", "Pilot", "", None),
    (
        "Find <b>free</b> *berths* [x](javascript:alert(1))",
        "Pilot",
        "",
        None,
    ),
    ("Find berths vs. moorings", "Pilot", "", None),
    ("Start een schip", "Pilot", "", None),
    // The persona.
    (
        "Find a berth",
        "Ukrainian pilot",
        "",
        Some("As a Ukrainian pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "X-ray technician",
        "",
        Some("As an X-ray technician, I want to find a berth."),
    ),
    (
        "Find a berth",
        "MSc student",
        "",
        Some("As an MSc student, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Customer (retail)",
        "",
        Some("As a Customer (retail), I want to find a berth."),
    ),
    ("Find a berth", "SWIFT operator", "", None),
    ("Find a berth", "SOX auditor", "", None),
    ("Find a berth", "NATO officer", "", None),
    ("Find a berth", "SEPA clerk", "", None),
    ("Find a berth", "Everyone", "", None),
    ("Find a berth", "Legal", "", None),
    ("Find a berth", "Public", "", None),
    ("Find a berth", "Police", "", None),
    ("Find a berth", "John Smith", "", None),
    ("Find a berth", "Peter Baker", "", None),
    ("Find a berth", "Children", "", None),
    ("Find a berth", "Pilots", "", None),
    ("Find a berth", "IT", "", None),
    ("Find a berth", "Data", "", None),
    ("Find a berth", "The harbour board", "", None),
    ("Find a berth", "Customer / supplier", "", None),
    // The outcome.
    (
        "Find a berth",
        "Pilot",
        "Quick departure",
        Some(
            "As a Pilot, I want to find a berth, so that I can achieve quick \
             departure.",
        ),
    ),
    (
        "Find a berth",
        "Pilot",
        "Reduce the fuel used",
        Some(
            "As a Pilot, I want to find a berth, so that I can reduce the \
             fuel used.",
        ),
    ),
    (
        "Find a berth",
        "Pilot",
        "Basel III compliance",
        Some(
            "As a Pilot, I want to find a berth, so that I can achieve Basel \
             III compliance.",
        ),
    ),
    (
        "Find a berth",
        "Pilot",
        "Rotterdam throughput growth",
        Some(
            "As a Pilot, I want to find a berth, so that I can achieve \
             Rotterdam throughput growth.",
        ),
    ),
    (
        "Find a berth",
        "Pilot",
        "Access control",
        Some(
            "As a Pilot, I want to find a berth, so that I can achieve access \
             control.",
        ),
    ),
    (
        "Find a berth",
        "Pilot",
        "100% occupancy",
        Some(
            "As a Pilot, I want to find a berth, so that I can achieve 100% \
             occupancy.",
        ),
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessels leave on time",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Every vessel gets a berth",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Nobody waits",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Customers happy",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Better",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessels need supervision",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessel supervision improves safety",
        Some("As a Pilot, I want to find a berth."),
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessels, crews and cargo leave safely",
        Some("As a Pilot, I want to find a berth."),
    ),
];

#[tokio::test]
async fn a_built_sentence_is_right_or_there_is_none() -> Result<()> {
    let mut turtle = String::new();
    for (index, (label, persona, outcome, _)) in CASES.iter().enumerate() {
        turtle.push_str(&format!(
            "h:p{index} a persona:Persona ; rdfs:label \"{persona}\" .
h:s{index} a story:Story ; annotation:slug \"s{index}\" ; rdfs:label \
             \"{label}\" ;
  story:partOfUseCase h:operations ; story:playedBy h:p{index} .
"
        ));
        if !outcome.is_empty() {
            turtle.push_str(&format!(
                "h:o{index} a outcome:Outcome ; rdfs:label \"{outcome}\" .
h:s{index} story:contributesTo h:o{index} .
"
            ));
        }
    }
    let built = harbour(&[("operations/more/use-case.ttl", &turtle)]).await?;
    let site = built.site();
    let mut wrong = Vec::new();
    for (index, (label, persona, outcome, expected)) in CASES.iter().enumerate()
    {
        let story = page(&site, &format!("story/operations/s{index}"));
        let found = texts(&story, ".ga-sentence");
        if found.first().map(String::as_str) != *expected {
            wrong.push(format!(
                "{label:?}, {persona:?}, {outcome:?}: {found:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}
