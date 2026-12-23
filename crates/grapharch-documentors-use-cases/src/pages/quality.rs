//! How complete the statements about one use case are: checks that count
//! facts, never a judgement.
use {
    super::{
        contents::{Contents, implementations, outcomes},
        facts::Facts,
        model::UseCase,
        vocabulary::{HAS_SCENARIO, STORY_PERSONA, WORKFLOW},
    },
    oxrdf::NamedNode,
};

/// One question asked of the graph, about one thing or about each of many.
pub(super) struct Check {
    pub(super) question: &'static str,
    pub(super) asked:    &'static str,
    pub(super) met:      usize,
    pub(super) total:    usize,
    /// The things that do not meet it.
    // bounded: the use case's stories and outcomes.
    pub(super) unmet: Vec<NamedNode>,
}

pub(super) struct Quality {
    pub(super) checks: Vec<Check>, // bounded: the nine checks below.
}

/// Whether a description says something: `TODO` and its like do not.
pub(super) fn described(facts: &Facts, iri: &NamedNode) -> bool {
    facts.markdown(iri).is_some_and(says) ||
        facts.description(iri).is_some_and(says) ||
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

impl Check {
    /// A question about one thing.
    fn own(question: &'static str, asked: &'static str, met: bool) -> Self {
        Self {
            question,
            asked,
            met: usize::from(met),
            total: 1,
            unmet: Vec::new(),
        }
    }
}

/// A question about a story, and whether it meets it.
type StoryCheck = (&'static str, fn(&Facts, &NamedNode) -> bool);

/// What is asked of a story, by itself or as one of a use case's stories.
const STORY_CHECKS: [StoryCheck; 5] = [
    ("Is described", described),
    ("Names a persona", |facts, story| {
        facts.nodes(story, STORY_PERSONA).next().is_some()
    }),
    ("Contributes to an outcome", |facts, story| {
        !outcomes(facts, story).is_empty()
    }),
    ("Has a query or a workflow", |facts, story| {
        implementations(facts, story)
            .into_iter()
            .any(|implementation| {
                facts.is_a(implementation, WORKFLOW) ||
                    facts.has_query(implementation)
            })
    }),
    ("Has a scenario", |facts, story| {
        facts.nodes(story, HAS_SCENARIO).next().is_some()
    }),
];

impl Quality {
    pub(super) fn of(
        facts: &Facts,
        case: &UseCase,
        contents: &Contents,
    ) -> Self {
        Self {
            checks: [
                Check::own(
                    "Has a stereotype",
                    "The use case",
                    case.object.badge.is_some(),
                ),
                Check::own(
                    "Is described",
                    "The use case",
                    described(facts, &case.object.iri),
                ),
                Check::own(
                    "Has an outcome",
                    "The use case or one of its stories",
                    !contents.outcomes.is_empty(),
                ),
                Check::own(
                    "Involves a persona",
                    "The use case or one of its stories",
                    contents.personas.values().any(|stated| {
                        stated.by_case || !stated.stories.is_empty()
                    }),
                ),
            ]
            .into_iter()
            .chain(STORY_CHECKS.iter().map(|(question, meets)| {
                let unmet: Vec<NamedNode> = case
                    .stories
                    .iter()
                    .filter(|story| !meets(facts, story))
                    .cloned()
                    .collect(); // bounded: see `Check::unmet`.
                Check {
                    question,
                    asked: "Each story",
                    met: case.stories.len() - unmet.len(),
                    total: case.stories.len(),
                    unmet,
                }
            }))
            .collect(),
        }
    }

    /// The checks that ask something of a story, of one.
    pub(super) fn of_story(facts: &Facts, story: &NamedNode) -> Self {
        Self {
            checks: STORY_CHECKS
                .iter()
                .map(|(question, meets)| {
                    Check::own(question, "The story", meets(facts, story))
                })
                .collect(),
        }
    }

    pub(super) fn met(&self) -> usize {
        self.checks.iter().map(|check| check.met).sum()
    }

    pub(super) fn total(&self) -> usize {
        self.checks.iter().map(|check| check.total).sum()
    }

    /// The checks met of those made, as the rail shows it.
    pub(super) fn summary(&self) -> String {
        format!("{}/{}", self.met(), self.total())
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
