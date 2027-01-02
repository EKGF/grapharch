//! The tree from an outcome to the broader ones it contributes to, and what
//! a persona does in each use case.
use {
    crate::site_fixture,
    anyhow::Result,
    site_fixture::{harbour, page, texts},
};

/// What the page of the thing at `route` says.
fn said(site: &std::path::Path, route: &str) -> String {
    texts(&page(site, route), "main").join(" ")
}

#[tokio::test]
async fn an_outcome_leads_to_the_broader_ones_and_back() -> Result<()> {
    let built = harbour(&[(
        "operations/more/use-case.ttl",
        "ekgid:benefit a outcome:Outcome ; rdfs:label \"Shorter queues\"@en ;
  annotation:slug \"benefit\" ; outcome:contributesTo ekgid:goal .
ekgid:goal a outcome:Outcome ; rdfs:label \"Ships leave on time\"@en ;
  annotation:slug \"goal\" ; outcome:contributesTo ekgid:theme , ekgid:unknown \
         .
ekgid:theme a outcome:Outcome ; rdfs:label \"A reliable harbour\"@en ;
  annotation:slug \"theme\" ; outcome:contributesTo ekgid:goal .
ekgid:operations outcome:hasOutcome ekgid:benefit .
",
    )])
    .await?;
    let site = built.site();
    let benefit = said(&site, "outcome/benefit");
    assert!(benefit.contains("Contributes to"), "{benefit}");
    assert!(
        benefit.contains("Ships leave on time"),
        "{benefit}"
    );
    assert!(!benefit.contains("Achieved through"), "{benefit}");
    // No use case states the goal or the theme: each has a page all the same,
    // and a cycle ends. Nothing describes the fourth outcome, so it is not
    // shown by its identifier.
    let goal = said(&site, "outcome/goal");
    for words in [
        "Contributes to",
        "A reliable harbour",
        "Achieved through",
        "Shorter queues",
    ] {
        assert!(goal.contains(words), "{words}: {goal}");
    }
    assert!(!goal.contains("unknown"), "{goal}");
    assert!(said(&site, "outcome/theme").contains("Ships leave on time"));
    Ok(())
}

#[tokio::test]
async fn a_persona_does_something_in_each_use_case() -> Result<()> {
    let built = harbour(&[(
        "operations/more/use-case.ttl",
        "ekgid:who a persona:Persona ; rdfs:label \"Pilot\"@en ;
  annotation:slug \"who\" ; rdfs:comment \"Steers ships.\"@en .
h:guides a persona:UseCaseInvolvement ; persona:involvedPersona ekgid:who ;
  persona:useCase ekgid:operations ;
  rdfs:comment \"Guides ships to their berth.\"@en .
",
    )])
    .await?;
    let site = built.site();
    let case = said(&site, "uc/area/operations/-/personas");
    assert!(
        case.contains("Guides ships to their berth."),
        "{case}"
    );
    assert!(!case.contains("Steers ships."), "{case}");
    for route in ["persona/who", "persona/who/-/use-cases"] {
        let found = said(&site, route);
        assert!(
            found.contains("Guides ships to their berth."),
            "{route}: {found}"
        );
    }
    Ok(())
}
