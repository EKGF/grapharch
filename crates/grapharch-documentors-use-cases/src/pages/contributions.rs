//! What a story adds to its outcomes, in its own words.
use {
    super::{
        contents::{contribution, outcomes},
        facts::Facts,
        issues::{Issues, Problem},
        long::InFull,
        model::Story,
        phrase::Phrase,
        text::{cell, summary},
        texts::is_english,
        vocabulary::{
            OUTCOME_CONTRIBUTION,
            OUTCOME_TARGET,
            SO_THAT,
            STORY_CONTRIBUTION,
        },
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// Texts of one story about one outcome that a sentence or a row shows.
const SHOWN: usize = 4;

/// The outcomes of one story, each with the contributions to it.
pub(super) struct Contributions<'a> {
    facts:   &'a Facts,
    // bounded: one story's facts.
    targets: BTreeMap<&'a NamedNode, Vec<&'a NamedNode>>,
}

impl<'a> Contributions<'a> {
    pub(super) fn of(facts: &'a Facts, story: &NamedNode) -> Self {
        let mut targets: BTreeMap<&NamedNode, Vec<&NamedNode>> =
            outcomes(facts, story)
                .into_iter()
                .map(|outcome| (outcome, Vec::new()))
                .collect(); // bounded: one story's facts.
        for link in facts.nodes(story, STORY_CONTRIBUTION) {
            for outcome in facts.nodes(link, OUTCOME_TARGET) {
                let links = targets.entry(outcome).or_default();
                if links.last() != Some(&link) {
                    links.push(link);
                }
            }
        }
        Self { facts, targets }
    }

    /// In the order of the IRIs of the outcomes.
    pub(super) fn iter(&self) -> impl Iterator<Item = Contribution<'_>> {
        self.targets.iter().map(|(outcome, links)| {
            Contribution { facts: self.facts, outcome, links }
        })
    }

    pub(super) fn len(&self) -> usize { self.targets.len() }

    pub(super) fn to(&self, outcome: &NamedNode) -> Option<Contribution<'_>> {
        self.targets.get_key_value(outcome).map(|(outcome, links)| {
            Contribution { facts: self.facts, outcome, links }
        })
    }

    /// The texts that the pages of the story shorten.
    pub(super) fn in_full(&self) -> InFull {
        let mut full = InFull::default();
        for contribution in self.iter() {
            for phrase in contribution.all_phrases() {
                if let Some(text) = phrase.in_full() {
                    full.add(&text);
                }
            }
            for text in contribution.descriptions() {
                if summary(text) != cell(text) {
                    full.add(text);
                }
            }
        }
        full
    }
}

/// What one story adds to one outcome. A story that names the outcome
/// directly has nothing to add.
pub(super) struct Contribution<'a> {
    facts:   &'a Facts,
    outcome: &'a NamedNode,
    links:   &'a [&'a NamedNode],
}

impl<'a> Contribution<'a> {
    pub(super) fn outcome(&self) -> &'a NamedNode { self.outcome }

    /// The phrases for the sentence, each once.
    pub(super) fn phrases(&self) -> Vec<String> {
        Self::first(
            self.all_phrases().iter().map(Phrase::in_sentence).collect(), /* bounded: one story's facts. */
        )
    }

    /// What the story says of its contribution, or else what its use case
    /// `home` says, as Markdown.
    pub(super) fn words(&self, home: Option<&NamedNode>) -> Option<String> {
        let phrases = self
            .all_phrases()
            .iter()
            .map(|phrase| cell(&phrase.by_itself()))
            .collect(); // bounded: one story's facts.
        let descriptions =
            self.descriptions().into_iter().map(summary).collect(); // bounded: one story's facts.
        let mut own = Self::first(phrases);
        own.extend(Self::first(descriptions));
        if own.is_empty() {
            home.and_then(|case| contribution(self.facts, self.outcome, case))
                .map(summary)
        } else {
            Some(own.join(" "))
        }
    }

    /// Each contribution's phrase; only the English ones when there are any.
    fn all_phrases(&self) -> Vec<Phrase> {
        let mut phrases: Vec<Phrase> = self
            .links
            .iter()
            .filter_map(|link| Phrase::best(self.facts, link))
            .collect(); // bounded: one story's facts.
        if phrases.iter().any(Phrase::is_english) {
            phrases.retain(Phrase::is_english);
        }
        phrases
    }

    /// Each contribution's description; only the English ones when there are
    /// any.
    fn descriptions(&self) -> Vec<&'a str> {
        let mut found: Vec<_> = self
            .links
            .iter()
            .filter_map(|link| self.facts.best(link, OUTCOME_CONTRIBUTION))
            .collect(); // bounded: one story's facts.
        if found.iter().any(|text| is_english(text)) {
            found.retain(|text| is_english(text));
        }
        found.into_iter().map(|text| text.value()).collect() // bounded: one story's facts.
    }

    /// The first of `texts`, each once, and how many more there are.
    fn first(texts: Vec<String>) -> Vec<String> {
        let mut known = BTreeSet::new(); // bounded: one story's facts.
        let mut texts: Vec<String> = texts
            .into_iter()
            .filter(|text| known.insert(text.clone()))
            .collect(); // bounded: one story's facts.
        // One more is not worth counting.
        if texts.len() > SHOWN + 1 {
            let more = texts.len() - SHOWN;
            texts.truncate(SHOWN);
            texts.push(format!("{more} more"));
        }
        texts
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
                match Phrase::new(literal) {
                    None => self.unclear(issues, "has a phrase without words"),
                    Some(phrase) => {
                        for slip in phrase.slips() {
                            self.unclear(
                                issues,
                                &slip.message(literal.value().trim()),
                            );
                        }
                    },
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
