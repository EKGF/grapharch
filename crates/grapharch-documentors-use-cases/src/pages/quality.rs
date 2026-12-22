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

impl Quality {
    pub(super) fn of(
        facts: &Facts,
        case: &UseCase,
        contents: &Contents,
    ) -> Self {
        let own = |question, asked, met: bool| {
            Check {
                question,
                asked,
                met: usize::from(met),
                total: 1,
                unmet: Vec::new(),
            }
        };
        let each = |question,
                    asked,
                    things: Vec<&NamedNode>,
                    meets: &dyn Fn(&NamedNode) -> bool| {
            let unmet: Vec<NamedNode> = things
                .iter()
                .filter(|iri| !meets(iri))
                .map(|iri| (*iri).clone())
                .collect(); // bounded: see `Check::unmet`.
            Check {
                question,
                asked,
                met: things.len() - unmet.len(),
                total: things.len(),
                unmet,
            }
        };
        let stories = || case.stories.iter().collect::<Vec<_>>();
        Self {
            checks: vec![
                own(
                    "Has a stereotype",
                    "The use case",
                    case.stereotype.is_some(),
                ),
                own(
                    "Is described",
                    "The use case",
                    described(facts, &case.iri),
                ),
                own(
                    "Has an outcome",
                    "The use case or one of its stories",
                    !contents.outcomes.is_empty(),
                ),
                own(
                    "Involves a persona",
                    "The use case or one of its stories",
                    contents.personas.values().any(|stated| {
                        stated.by_case || !stated.stories.is_empty()
                    }),
                ),
                each(
                    "Is described",
                    "Each story",
                    stories(),
                    &|story| described(facts, story),
                ),
                each(
                    "Names a persona",
                    "Each story",
                    stories(),
                    &|story| facts.nodes(story, STORY_PERSONA).next().is_some(),
                ),
                each(
                    "Contributes to an outcome",
                    "Each story",
                    stories(),
                    &|story| !outcomes(facts, story).is_empty(),
                ),
                each(
                    "Has a query or a workflow",
                    "Each story",
                    stories(),
                    &|story| {
                        implementations(facts, story).into_iter().any(
                            |implementation| {
                                facts.is_a(implementation, WORKFLOW) ||
                                    facts.has_query(implementation)
                            },
                        )
                    },
                ),
                each(
                    "Has a scenario",
                    "Each story",
                    stories(),
                    &|story| facts.nodes(story, HAS_SCENARIO).next().is_some(),
                ),
            ],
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
