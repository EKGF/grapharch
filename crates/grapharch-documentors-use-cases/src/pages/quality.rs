//! How complete the statements about one story are: checks that count facts,
//! never a judgement.
use {
    super::{
        contents::{implementations, outcomes},
        facts::Facts,
        vocabulary::{HAS_SCENARIO, STORY_PERSONA, WORKFLOW},
    },
    oxrdf::NamedNode,
};

/// One question asked of the graph about a story.
pub(super) struct Check {
    pub(super) question: &'static str,
    pub(super) met:      bool,
}

/// What the page of a story says about it. A use case has a score, over
/// everything beneath it: see [`Standing`](super::standing::Standing).
pub(super) struct Quality {
    pub(super) checks: Vec<Check>, // bounded: STORY_CHECKS.
}

/// Whether a description says something: `TODO` and its like do not.
pub(super) fn described(facts: &Facts, iri: &NamedNode) -> bool {
    facts.markdown(iri).is_some_and(says) ||
        facts.descriptions(iri).any(says) ||
        facts.subtitle(iri).is_some_and(says)
}

/// Whether a text is more than a reminder to write one, such as `TODO` or
/// `TBD: describe this`.
pub(super) fn says(text: &str) -> bool {
    let text = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    let end = text
        .find(|c: char| !c.is_alphanumeric())
        .unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let reminder = matches!(
        word.to_lowercase().as_str(),
        "todo" | "tbd" | "tba"
    );
    // A sentence may start with such a word: "Todo lists of a team".
    let alone = !rest.contains(char::is_alphanumeric) ||
        rest.trim_start().starts_with(':') ||
        word.chars().all(char::is_uppercase);
    !(word.is_empty() || reminder && alone)
}

/// Whether a story has a query or a workflow.
pub(super) fn implemented(facts: &Facts, story: &NamedNode) -> bool {
    implementations(facts, story)
        .into_iter()
        .any(|implementation| {
            facts.is_a(implementation, WORKFLOW) ||
                facts.has_query(implementation)
        })
}

/// A question about a story, and whether it meets it.
type StoryCheck = (&'static str, fn(&Facts, &NamedNode) -> bool);

/// What is asked of a story. Its description follows from its persona, label
/// and outcome, so it is not asked for another.
const STORY_CHECKS: [StoryCheck; 4] = [
    ("Names a persona", |facts, story| {
        facts.nodes(story, STORY_PERSONA).next().is_some()
    }),
    ("Contributes to an outcome", |facts, story| {
        !outcomes(facts, story).is_empty()
    }),
    ("Has a query or a workflow", implemented),
    ("Has a scenario", |facts, story| {
        facts.nodes(story, HAS_SCENARIO).next().is_some()
    }),
];

impl Quality {
    pub(super) fn of(facts: &Facts, story: &NamedNode) -> Self {
        Self {
            checks: STORY_CHECKS
                .iter()
                .map(|(question, meets)| {
                    Check { question, met: meets(facts, story) }
                })
                .collect(),
        }
    }

    pub(super) fn met(&self) -> usize {
        self.checks.iter().filter(|check| check.met).count()
    }

    /// The checks met of those made, as the rail shows it.
    pub(super) fn summary(&self) -> String {
        format!("{}/{}", self.met(), self.checks.len())
    }
}

#[cfg(test)]
mod tests {
    use super::says;

    #[test]
    fn a_reminder_to_write_a_description_is_not_one() {
        for reminder in [
            "",
            "  - ",
            "TODO",
            "*tbd*",
            "TODO: Add description here.",
            "TODO add a description",
            "todo: later",
            "(TBA)",
        ] {
            assert!(!says(reminder), "{reminder:?}");
        }
        for description in
            ["Todo lists of a team.", "Plans berths.", "3 cranes"]
        {
            assert!(says(description), "{description:?}");
        }
    }
}
