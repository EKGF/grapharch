//! What a story adds to an outcome, in the words that follow "so that".
use {
    super::{
        contents::{contribution, outcomes},
        facts::Facts,
        issues::{Issues, Problem},
        model::Story,
        text::cell,
        vocabulary::{
            OUTCOME_CONTRIBUTION,
            OUTCOME_TARGET,
            SO_THAT,
            STORY_CONTRIBUTION,
        },
    },
    oxrdf::{Literal, NamedNode},
    std::collections::BTreeSet,
};

const SO_THAT_WORDS: &str = "so that";

/// The contributions of one story to one of its outcomes. A story that names
/// the outcome directly has none, and nothing to add.
pub(super) struct Contributions<'a> {
    facts:   &'a Facts,
    outcome: &'a NamedNode,
    // bounded: one story's facts.
    links:   Vec<&'a NamedNode>,
}

impl<'a> Contributions<'a> {
    /// For each outcome of `story`, once.
    pub(super) fn of(facts: &'a Facts, story: &NamedNode) -> Vec<Self> {
        outcomes(facts, story)
            .into_iter()
            .map(|outcome| Self::to(facts, story, outcome))
            .collect() // bounded: one story's facts.
    }

    pub(super) fn to(
        facts: &'a Facts,
        story: &NamedNode,
        outcome: &'a NamedNode,
    ) -> Self {
        let links = facts
            .nodes(story, STORY_CONTRIBUTION)
            .filter(|link| {
                facts.nodes(link, OUTCOME_TARGET).any(|to| to == outcome)
            })
            .collect(); // bounded: one story's facts.
        Self { facts, outcome, links }
    }

    pub(super) fn outcome(&self) -> &'a NamedNode { self.outcome }

    /// The phrases for the sentence, each once. One in another language is
    /// quoted, as a label is.
    pub(super) fn phrases(&self) -> Vec<String> {
        let mut found = Vec::new(); // bounded: one story's facts.
        for link in &self.links {
            let Some(phrase) = Phrase::best(self.facts, link) else {
                continue
            };
            let words = if phrase.is_english() {
                cell(&phrase.words)
            } else {
                format!("“{}”", cell(&phrase.words))
            };
            if !found.contains(&words) {
                found.push(words);
            }
        }
        found
    }

    /// What the story says of its contribution, or else what its use case
    /// `home` says.
    pub(super) fn words(&self, home: Option<&NamedNode>) -> Option<String> {
        // bounded: one story's facts.
        let own: Vec<String> = self
            .links
            .iter()
            .filter_map(|link| {
                Phrase::best(self.facts, link)
                    .map(|phrase| phrase.by_itself())
                    .or_else(|| {
                        self.facts
                            .text(link, OUTCOME_CONTRIBUTION)
                            .map(str::to_owned)
                    })
            })
            .collect();
        if own.is_empty() {
            home.and_then(|case| contribution(self.facts, self.outcome, case))
                .map(str::to_owned)
        } else {
            Some(own.join(" "))
        }
    }
}

/// The words after "so that", without these two and without a full stop:
/// the sentence has both.
struct Phrase {
    words:    String,
    language: Option<String>,
}

impl Phrase {
    /// `None` when there are no words.
    fn new(literal: &Literal) -> Option<Self> {
        let mut words = literal
            .value()
            .split_whitespace()
            .collect::<Vec<_>>() // bounded: one phrase.
            .join(" ");
        if Self::ends_in_full_stop(&words) {
            words.pop();
        }
        if let Some(rest) = Self::after_so_that(&words) {
            words = rest.to_owned();
        }
        let words = words.trim().to_owned();
        (!words.is_empty()).then(|| {
            Self {
                words,
                language: literal.language().map(str::to_owned),
            }
        })
    }

    /// The one to show: English, else without a language, else any.
    fn best(facts: &Facts, link: &NamedNode) -> Option<Self> {
        facts
            .literals(link, SO_THAT)
            .filter_map(Self::new)
            .min_by_key(|phrase| {
                match &phrase.language {
                    Some(_) if phrase.is_english() => 0,
                    None => 1,
                    Some(_) => 2,
                }
            })
    }

    /// The phrase where no sentence is around it: "So that we wait less."
    fn by_itself(&self) -> String {
        let words = &self.words;
        if !self.is_english() {
            return format!("“{words}”");
        }
        let stop = if words.ends_with('.') { "" } else { "." };
        format!("So that {words}{stop}")
    }

    fn is_english(&self) -> bool {
        self.language
            .as_deref()
            .is_none_or(|language| language.starts_with("en"))
    }

    fn after_so_that(words: &str) -> Option<&str> {
        let start = words.get(..SO_THAT_WORDS.len())?;
        let rest = &words[SO_THAT_WORDS.len()..];
        (start.eq_ignore_ascii_case(SO_THAT_WORDS) &&
            (rest.is_empty() || rest.starts_with([' ', ','])))
        .then(|| rest.trim_start_matches([' ', ',']))
    }

    /// Not the end of "and so on..." or of "in the U.S.".
    fn ends_in_full_stop(words: &str) -> bool {
        let last = words.rsplit(' ').next().unwrap_or(words);
        last.strip_suffix('.')
            .is_some_and(|word| !word.contains('.'))
    }
}

impl Story {
    /// Report each contribution that does not name one outcome, and each
    /// phrase that the sentence cannot take as it is written.
    pub(super) fn check_contributions(
        &self,
        facts: &Facts,
        issues: &mut Issues,
    ) {
        for link in facts.nodes(&self.object.iri, STORY_CONTRIBUTION) {
            let targets = facts
                .nodes(link, OUTCOME_TARGET)
                .collect::<BTreeSet<_>>() // bounded: one contribution.
                .len();
            if targets != 1 {
                self.unclear(
                    issues,
                    &format!("names {targets} outcomes instead of one"),
                );
            }
            let mut languages = BTreeSet::new(); // bounded: one contribution.
            for literal in facts.literals(link, SO_THAT) {
                let words = literal.value().trim();
                if Phrase::new(literal).is_none() {
                    self.unclear(issues, "has a phrase without words");
                } else if Phrase::after_so_that(words).is_some() {
                    self.unclear(
                        issues,
                        &format!(
                            "starts its phrase {words:?} with \"so that\""
                        ),
                    );
                } else if Phrase::ends_in_full_stop(words) {
                    self.unclear(
                        issues,
                        &format!("ends its phrase {words:?} with a full stop"),
                    );
                }
                if !languages.insert(literal.language()) {
                    self.unclear(
                        issues,
                        &format!(
                            "has several phrases {}",
                            literal.language().map_or_else(
                                || "without a language".to_owned(),
                                |language| format!("in {language:?}")
                            )
                        ),
                    );
                }
            }
        }
    }

    fn unclear(&self, issues: &mut Issues, what: &str) {
        issues.add(
            Problem::StoryUnclearContribution,
            &self.object.iri,
            format!(
                "a contribution of story {:?} {what}",
                self.object.title
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use {super::Phrase, oxrdf::Literal};

    #[test]
    fn a_phrase_is_the_words_between_so_that_and_the_full_stop() {
        for (written, expected) in [
            ("we spend less time", Some("we spend less time")),
            (
                "  we spend\n  less time ",
                Some("we spend less time"),
            ),
            (
                "so that we spend less time",
                Some("we spend less time"),
            ),
            (
                "So that, we spend less time.",
                Some("we spend less time"),
            ),
            ("we spend less time.", Some("we spend less time")),
            (
                "we trade in the U.S.",
                Some("we trade in the U.S."),
            ),
            (
                "we save time, money...",
                Some("we save time, money..."),
            ),
            (
                "so thatched roofs last",
                Some("so thatched roofs last"),
            ),
            ("één blik is genoeg", Some("één blik is genoeg")),
            ("so tháát", Some("so tháát")),
            ("", None),
            (" \n ", None),
            (".", None),
            ("so that", None),
            ("So that.", None),
        ] {
            let phrase = Phrase::new(&Literal::new_simple_literal(written));
            assert_eq!(
                phrase.as_ref().map(|phrase| phrase.words.as_str()),
                expected,
                "{written:?}"
            );
        }
    }
}
