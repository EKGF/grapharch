//! The sentence that says what a story is: "As a …, I want to …, so that …".
//! It follows from the persona, the label and the outcomes of the story
//! alone; what else describes the story plays no part in it.
use {
    super::{
        contributions::Contributions,
        english::{Persona, is_action, listed, lowered, phrase},
        facts::Facts,
        long::Long,
        model::Model,
        ordinary::without_stop,
        outcome_name::{OutcomeName, Wording},
        site::{Site, link},
        text::{cell, summary},
        vocabulary::STORY_PERSONA,
    },
    oxrdf::NamedNode,
    std::collections::BTreeMap,
};

/// Personas, and outcomes, that one sentence names.
const MOST_NAMED: usize = 12;

/// The sentence of one story that has a label.
pub(super) struct Sentence<'a> {
    facts: &'a Facts,
    story: &'a NamedNode,
    label: &'a str,
}

/// Where the names in a sentence lead.
#[derive(Clone, Copy)]
enum Names<'a> {
    /// To their pages, from the page at this route.
    Linked(&'a Site<'a>, &'a str),
    /// Nowhere: they are words.
    Plain,
}

impl<'a> Sentence<'a> {
    pub(super) fn of(facts: &'a Facts, story: &'a NamedNode) -> Option<Self> {
        let label = facts.label(story)?;
        Some(Self { facts, story, label })
    }

    /// The sentence as Markdown for the page at `route`, in which the
    /// personas and outcomes are links.
    pub(super) fn linked(&self, site: &Site<'_>, route: &str) -> String {
        self.written(Names::Linked(site, route))
    }

    /// The sentences in words alone, for lists, which name a story in many
    /// places.
    // bounded: the stories, each with a sentence of limited length.
    pub(super) fn all(
        facts: &Facts,
        model: &Model,
    ) -> BTreeMap<NamedNode, String> {
        model
            .stories
            .keys()
            .filter_map(|story| {
                let sentence = Sentence::of(facts, story)?;
                Some((story.clone(), sentence.written(Names::Plain)))
            })
            .collect()
    }

    fn written(&self, names: Names<'_>) -> String {
        let mut sentence = self.unfinished(names);
        // The last word may have a full stop of its own, inside its link.
        if !self.unfinished(Names::Plain).ends_with('.') {
            sentence.push('.');
        }
        sentence
    }

    fn unfinished(&self, names: Names<'_>) -> String {
        let mut sentence = self.wanted();
        if let Some(who) = self.who(names) {
            sentence = format!("{who}, {sentence}");
        }
        if let Some(why) = self.why(names) {
            sentence.push_str(", so that ");
            sentence.push_str(&why);
        }
        sentence
    }

    /// `text`, by which the sentence calls `iri`.
    fn name(&self, iri: &NamedNode, text: &str, names: Names<'_>) -> String {
        let text = Long(text).short();
        match names {
            Names::Linked(site, route) => {
                let name = site.object(iri).map_or_else(
                    || cell(&text),
                    |object| link(&text, route, &object.route),
                );
                format!("**{name}**")
            },
            Names::Plain => cell(&text),
        }
    }

    /// "As a Pilot", or "In the role of Police" when a label may not have an
    /// article.
    fn who(&self, names: Names<'_>) -> Option<String> {
        let facts = self.facts;
        let mut personas: Vec<&NamedNode> =
            facts.nodes(self.story, STORY_PERSONA).collect(); // bounded: one story's facts.
        let more = personas.len().saturating_sub(MOST_NAMED);
        personas.truncate(MOST_NAMED);
        if personas.is_empty() {
            return None;
        }
        let with_articles: Option<Vec<String>> = personas
            .iter()
            .map(|persona| {
                let label = phrase(facts.english_label(persona)?)?;
                Some(format!(
                    "{}{}",
                    Persona(label).article()?,
                    self.name(persona, label, names)
                ))
            })
            .collect(); // bounded: one story's facts.
        let others = (more > 0).then(|| format!("one of {more} more"));
        Some(with_articles.map_or_else(
            || {
                let mut titles: Vec<String> = personas
                    .iter()
                    .map(|persona| {
                        let title = facts.title(persona);
                        self.name(persona, without_stop(&title), names)
                    })
                    .collect(); // bounded: one story's facts.
                titles.extend(others.clone());
                format!("In the role of {}", listed(&titles, "or"))
            },
            |mut personas| {
                personas.extend(others.clone());
                format!("As {}", listed(&personas, "or"))
            },
        ))
    }

    /// "I want to find a berth", or "I want “Access control”" when the label
    /// may not start with a verb.
    fn wanted(&self) -> String {
        self.facts
            .english_label(self.story)
            .and_then(phrase)
            .filter(|label| is_action(label))
            .map_or_else(
                || {
                    let label = Long(without_stop(self.label)).short();
                    format!("I want “{}”", cell(&label))
                },
                |label| format!("I want to {}", cell(&lowered(label))),
            )
    }

    /// What the outcomes make so.
    fn why(&self, names: Names<'_>) -> Option<String> {
        let facts = self.facts;
        // bounded: one story's facts.
        let mut told = Vec::new();
        let mut done = Vec::new();
        let mut achieved = Vec::new();
        let mut clauses = Vec::new();
        let mut helped = Vec::new();
        let contributions = Contributions::of(facts, self.story);
        for contribution in contributions.iter().take(MOST_NAMED) {
            let aim = contribution.outcome();
            let phrases = contribution.phrases();
            if !phrases.is_empty() {
                told.push(format!(
                    "{} ({})",
                    listed(&phrases, "and"),
                    self.name(aim, without_stop(&facts.title(aim)), names)
                ));
                continue;
            }
            let title = facts.title(aim);
            let name = OutcomeName::new(&title, facts.english_label(aim));
            let (wording, text) = name.worded();
            let named = self.name(aim, &text, names);
            let of_its_kind = match wording {
                Wording::Do => &mut done,
                Wording::Achieve => &mut achieved,
                Wording::Clause => &mut clauses,
                Wording::Name => &mut helped,
            };
            of_its_kind.push(named);
        }
        if !achieved.is_empty() {
            done.push(format!("achieve {}", listed(&achieved, "and")));
        }
        // bounded: one story's facts.
        let mut reasons = told;
        if !done.is_empty() {
            reasons.push(format!("I can {}", listed(&done, "and")));
        }
        reasons.append(&mut clauses);
        match contributions.len().saturating_sub(MOST_NAMED) {
            0 => {},
            1 => helped.push("one more outcome".to_owned()),
            more => helped.push(format!("{more} more outcomes")),
        }
        if !helped.is_empty() {
            reasons.push(format!(
                "it contributes to {}",
                listed(&helped, "and")
            ));
        }
        (!reasons.is_empty()).then(|| reasons.join(", and that "))
    }
}

impl Site<'_> {
    /// The plain description or the subtitle, for one table cell; of a story
    /// its sentence.
    pub(super) fn summary(&self, iri: &NamedNode) -> String {
        if let Some(sentence) = self.sentences.get(iri) {
            return sentence.clone();
        }
        self.facts
            .description(iri)
            .or_else(|| self.facts.subtitle(iri))
            .map_or_else(|| "—".to_owned(), summary)
    }
}
