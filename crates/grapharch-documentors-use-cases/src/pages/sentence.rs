//! The sentence made for a story that nobody told as one: "As a …, I want
//! to …, so that …".
use {
    super::{
        contents::outcomes,
        english::{Outcome, Persona, is_action, listed, lowered, phrase},
        site::{Site, link},
        text::cell,
        vocabulary::STORY_PERSONA,
    },
    oxrdf::NamedNode,
};

/// `text`, the name of `iri` as the sentence spells it, linked to its page.
fn named(site: &Site<'_>, iri: &NamedNode, text: &str, route: &str) -> String {
    let name = match site.object(iri) {
        Some(object) => link(text, route, &object.route),
        None => cell(text),
    };
    format!("**{name}**")
}

/// The sentence made of the label of `story`, its persona and its outcome,
/// as Markdown, or `None` when they do not surely make a right one.
pub(super) fn built(
    site: &Site<'_>,
    story: &NamedNode,
    route: &str,
) -> Option<String> {
    let facts = site.facts;
    let label =
        phrase(facts.english_label(story)?).filter(|label| is_action(label))?;
    let personas: Vec<String> = facts
        .nodes(story, STORY_PERSONA)
        .map(|persona| {
            let label = phrase(facts.english_label(persona)?)?;
            Some(format!(
                "{}{}",
                Persona(label).article()?,
                named(site, persona, label, route)
            ))
        })
        .collect::<Option<_>>()?; // bounded: one story's facts.
    let mut sentence = if personas.is_empty() {
        "I want to ".to_owned()
    } else {
        format!("As {}, I want to ", listed(&personas, "or"))
    };
    sentence.push_str(&cell(&lowered(label)));
    // An outcome that surely fits nowhere is only in the rows below.
    let mut goals = Vec::new(); // bounded: one story's facts.
    let mut results = Vec::new(); // bounded: one story's facts.
    for aim in outcomes(facts, story) {
        let Some(label) = facts.english_label(aim).and_then(phrase) else {
            continue
        };
        if is_action(label) {
            goals.push(named(site, aim, &lowered(label), route));
        } else if Outcome(label).is_result() {
            let text = if Outcome(label).is_common(facts.descriptions(aim)) {
                lowered(label)
            } else {
                label.to_owned()
            };
            results.push(named(site, aim, &text, route));
        }
    }
    if !results.is_empty() {
        goals.push(format!("achieve {}", listed(&results, "and")));
    }
    if !goals.is_empty() {
        sentence.push_str(", so that I can ");
        sentence.push_str(&listed(&goals, "and"));
    }
    sentence.push('.');
    Some(sentence)
}
