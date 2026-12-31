//! The sentence of a story follows from its persona, its label and its
//! outcome, and there is one whatever these are called.
use {
    crate::site_fixture,
    anyhow::Result,
    site_fixture::{harbour, page, texts},
};

/// The label of a story, its persona and its outcome, and the sentence.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

const CASES: &[Case] = &[
    (
        "Find a berth",
        "Pilot",
        "",
        "As a Pilot, I want to find a berth.",
    ),
    (
        "Start the engine",
        "Pilot",
        "",
        "As a Pilot, I want to start the engine.",
    ),
    (
        "Find a berth.",
        "Pilot",
        "",
        "As a Pilot, I want to find a berth.",
    ),
    (
        "Show me the free berths",
        "Pilot",
        "",
        "As a Pilot, I want “Show me the free berths”.",
    ),
    (
        "Give me an overview",
        "Pilot",
        "",
        "As a Pilot, I want “Give me an overview”.",
    ),
    (
        "Find your berth",
        "Pilot",
        "",
        "As a Pilot, I want “Find your berth”.",
    ),
    (
        "Access control",
        "Pilot",
        "",
        "As a Pilot, I want “Access control”.",
    ),
    (
        "Route planning",
        "Pilot",
        "",
        "As a Pilot, I want “Route planning”.",
    ),
    (
        "Start date",
        "Pilot",
        "",
        "As a Pilot, I want “Start date”.",
    ),
    (
        "Order history",
        "Pilot",
        "",
        "As a Pilot, I want “Order history”.",
    ),
    (
        "Read access",
        "Pilot",
        "",
        "As a Pilot, I want “Read access”.",
    ),
    (
        "Set of berths",
        "Pilot",
        "",
        "As a Pilot, I want “Set of berths”.",
    ),
    (
        "Use cases",
        "Pilot",
        "",
        "As a Pilot, I want “Use cases”.",
    ),
    (
        "GET request",
        "Pilot",
        "",
        "As a Pilot, I want “GET request”.",
    ),
    (
        "FIND FREE BERTHS",
        "Pilot",
        "",
        "As a Pilot, I want “FIND FREE BERTHS”.",
    ),
    (
        "Track & trace a vessel",
        "Pilot",
        "",
        "As a Pilot, I want “Track & trace a vessel”.",
    ),
    (
        "Find berths vs. moorings",
        "Pilot",
        "",
        "As a Pilot, I want “Find berths vs. moorings”.",
    ),
    (
        "Which berths are free?",
        "Pilot",
        "",
        "As a Pilot, I want “Which berths are free?”.",
    ),
    (
        "Start een schip",
        "Pilot",
        "",
        "As a Pilot, I want “Start een schip”.",
    ),
    (
        "Find <b>free</b> *berths* [x](javascript:alert(1))",
        "Pilot",
        "",
        "As a Pilot, I want “Find <b>free</b> *berths* \
         [x](javascript:alert(1))”.",
    ),
    (
        "Find a berth",
        "Ukrainian pilot",
        "",
        "As a Ukrainian pilot, I want to find a berth.",
    ),
    (
        "Find a berth",
        "X-ray technician",
        "",
        "As an X-ray technician, I want to find a berth.",
    ),
    (
        "Find a berth",
        "MSc student",
        "",
        "As an MSc student, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Customer (retail)",
        "",
        "As a Customer (retail), I want to find a berth.",
    ),
    (
        "Find a berth",
        "SWIFT operator",
        "",
        "In the role of SWIFT operator, I want to find a berth.",
    ),
    (
        "Find a berth",
        "NATO officer",
        "",
        "In the role of NATO officer, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Everyone",
        "",
        "In the role of Everyone, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Legal",
        "",
        "In the role of Legal, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Police",
        "",
        "In the role of Police, I want to find a berth.",
    ),
    (
        "Find a berth",
        "John Smith",
        "",
        "In the role of John Smith, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Children",
        "",
        "In the role of Children, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Pilots",
        "",
        "In the role of Pilots, I want to find a berth.",
    ),
    (
        "Find a berth",
        "IT",
        "",
        "In the role of IT, I want to find a berth.",
    ),
    (
        "Find a berth",
        "The harbour board",
        "",
        "In the role of The harbour board, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Customer / supplier",
        "",
        "In the role of Customer / supplier, I want to find a berth.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Quick departure",
        "As a Pilot, I want to find a berth, so that I can achieve quick \
         departure.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Reduce the fuel used",
        "As a Pilot, I want to find a berth, so that I can reduce the fuel \
         used.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Basel III compliance",
        "As a Pilot, I want to find a berth, so that I can achieve Basel III \
         compliance.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Access control",
        "As a Pilot, I want to find a berth, so that I can achieve access \
         control.",
    ),
    (
        "Find a berth",
        "Pilot",
        "100% occupancy",
        "As a Pilot, I want to find a berth, so that I can achieve 100% \
         occupancy.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessels leave on time",
        "As a Pilot, I want to find a berth, so that vessels leave on time.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Every vessel gets a berth",
        "As a Pilot, I want to find a berth, so that every vessel gets a \
         berth.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Nobody waits",
        "As a Pilot, I want to find a berth, so that nobody waits.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessels need supervision",
        "As a Pilot, I want to find a berth, so that vessels need supervision.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessel supervision improves safety",
        "As a Pilot, I want to find a berth, so that vessel supervision \
         improves safety.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Customers happy",
        "As a Pilot, I want to find a berth, so that it contributes to \
         Customers happy.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Better",
        "As a Pilot, I want to find a berth, so that it contributes to Better.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Vessels, crews and cargo leave safely",
        "As a Pilot, I want to find a berth, so that it contributes to \
         Vessels, crews and cargo leave safely.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Show me the berths",
        "As a Pilot, I want to find a berth, so that it contributes to Show \
         me the berths.",
    ),
    (
        "Find a berth",
        "Pilot",
        "Phase 2: berths",
        "As a Pilot, I want to find a berth, so that it contributes to Phase \
         2: berths.",
    ),
    (
        "Access control",
        "Police",
        "Better",
        "In the role of Police, I want “Access control”, so that it \
         contributes to Better.",
    ),
];

#[tokio::test]
async fn every_story_with_a_label_has_its_sentence() -> Result<()> {
    let mut turtle = String::new();
    for (index, (label, persona, outcome, _)) in CASES.iter().enumerate() {
        turtle.push_str(&format!(
            "ekgid:p{index} a persona:Persona ; rdfs:label \"{persona}\" .
ekgid:s{index} a story:Story ; annotation:slug \"s{index}\" ; rdfs:label \
             \"{label}\" ;
  story:partOfUseCase ekgid:operations ; story:playedBy ekgid:p{index} .
"
        ));
        if !outcome.is_empty() {
            turtle.push_str(&format!(
                "ekgid:o{index} a outcome:Outcome ; rdfs:label \"{outcome}\" .
ekgid:s{index} story:contributesTo ekgid:o{index} .
"
            ));
        }
    }
    let built = harbour(&[("operations/more/use-case.ttl", &turtle)]).await?;
    let site = built.site();
    let mut wrong = Vec::new();
    for (index, (_, persona, outcome, expected)) in CASES.iter().enumerate() {
        let story = page(&site, &format!("story/operations/s{index}"));
        let found = texts(&story, ".ga-sentence");
        let links = texts(&story, ".ga-sentence strong a").len();
        let named = 1 + usize::from(!outcome.is_empty());
        if found != [*expected] || links != named {
            wrong.push(format!(
                "{persona:?}, {outcome:?}: {found:?}, {links}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

#[tokio::test]
async fn labels_in_another_language_stay_as_they_are() -> Result<()> {
    let built = harbour(&[(
        "operations/more/use-case.ttl",
        "ekgid:p a persona:Persona ; rdfs:label \"Loods\"@nl .
ekgid:o a outcome:Outcome ; rdfs:label \"Snel vertrek\"@nl .
ekgid:q a outcome:Outcome ; rdfs:label \"Quick departure\"@en .
ekgid:c a outcome:Outcome ; rdfs:label \"Vessels leave safely\"@en .
ekgid:s a story:Story ; annotation:slug \"s\" ; rdfs:label \"Find een \
         ligplaats\"@nl ;
  story:partOfUseCase ekgid:operations ; story:playedBy ekgid:p ;
  story:contributesTo ekgid:o , ekgid:q , ekgid:c .
",
    )])
    .await?;
    assert_eq!(
        texts(
            &page(&built.site(), "story/operations/s"),
            ".ga-sentence"
        ),
        [
            "In the role of Loods, I want “Find een ligplaats”, so that I can \
             achieve quick departure, and that vessels leave safely, and that \
             it contributes to Snel vertrek."
        ]
    );
    Ok(())
}

#[tokio::test]
async fn what_a_story_lacks_and_an_outcome_from_elsewhere_are_reported()
-> Result<()> {
    let built = harbour(&[(
        "operations/more/use-case.ttl",
        "ekgid:own a outcome:Outcome ; rdfs:label \"Own\" .
ekgid:above a outcome:Outcome ; rdfs:label \"Above\" .
ekgid:second a outcome:Outcome ; rdfs:label \"Second\" .
ekgid:linked a outcome:Outcome ; rdfs:label \"Linked\" .
ekgid:other a outcome:Outcome ; rdfs:label \"Other\" .
ekgid:lower a outcome:Outcome ; rdfs:label \"Lower\" .
ekgid:nobody a outcome:Outcome ; rdfs:label \"Unstated\" .
ekgid:pier a uc:UseCase ; rdfs:label \"Pier\" ; uc:partOf ekgid:quay , \
         ekgid:yard ;
  outcome:hasOutcome ekgid:own .
ekgid:quay a uc:UseCase ; rdfs:label \"Quay\" ; uc:partOf ekgid:dock .
ekgid:yard a uc:UseCase ; rdfs:label \"Yard\" ; outcome:hasOutcome \
         ekgid:second .
ekgid:dock a uc:UseCase ; rdfs:label \"Dock\" ; uc:partOf ekgid:quay ;
  outcome:hasOutcome ekgid:above .
h:link a outcome:OutcomeRelationship ; outcome:useCase ekgid:dock ;
  outcome:targetOutcome ekgid:linked .
ekgid:crane a uc:UseCase ; rdfs:label \"Crane\" ; uc:partOf ekgid:pier ;
  outcome:hasOutcome ekgid:lower .
ekgid:shed a uc:UseCase ; rdfs:label \"Shed\" ; outcome:hasOutcome ekgid:other \
         .
ekgid:s a story:Story ; annotation:slug \"s\" ; rdfs:label \"Find a berth\" ;
  story:partOfUseCase ekgid:pier ; story:playedBy ekgid:harbour-master ;
  story:contributesTo ekgid:own , ekgid:above , ekgid:second , ekgid:linked , \
         ekgid:other ,
    ekgid:lower , ekgid:nobody .
ekgid:bare a story:Story ; annotation:slug \"bare\" ; rdfs:label \"See the \
         quay\" ;
  story:partOfUseCase ekgid:pier .
",
    )])
    .await?;
    let site = built.site();
    let issues = std::fs::read_to_string(site.join("quality-issues.html"))?;
    let issues =
        texts(&scraper::Html::parse_document(&issues), "body").join(" ");
    for (outcome, reported) in [
        ("Own", false),
        ("Above", false),
        ("Second", false),
        ("Linked", false),
        ("Other", true),
        ("Lower", true),
        ("Unstated", true),
    ] {
        assert_eq!(
            issues.contains(&format!(
                "story \"Find a berth\" contributes to \"{outcome}\", which \
                 neither"
            )),
            reported,
            "{outcome}: {issues}"
        );
    }
    for lacks in ["names no persona", "names no outcome"] {
        assert!(
            issues.contains(&format!("story \"See the quay\" {lacks}")),
            "{issues}"
        );
        assert!(!issues.contains(&format!("story \"Find a berth\" {lacks}")));
    }
    // The page shows an outcome from elsewhere like any other.
    let story = page(&site, "story/pier/s");
    let named = texts(&story, ".ga-sentence strong a");
    assert_eq!(named.len(), 8, "{named:?}");
    assert_eq!(
        texts(&page(&site, "story/pier/bare"), ".ga-sentence"),
        ["I want to see the quay."]
    );
    Ok(())
}
