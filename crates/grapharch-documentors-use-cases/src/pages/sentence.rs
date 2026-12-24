//! The sentence that says what a story is: "As a …, I want to …, so that …".
//! It follows from the persona, the label and the outcomes of the story
//! alone; what else describes the story plays no part in it.
use {
    super::{
        contributions::Contributions,
        english::{Persona, is_action, listed, lowered, phrase},
        outcome_name::{OutcomeName, Wording},
        site::{Site, link},
        text::cell,
        vocabulary::STORY_PERSONA,
    },
    oxrdf::NamedNode,
};

/// The sentence of one story that has a label.
pub(super) struct Sentence<'a> {
    site:  &'a Site<'a>,
    story: &'a NamedNode,
    label: &'a str,
}

/// Where the names in a sentence lead.
#[derive(Clone, Copy)]
enum Names<'a> {
    /// To their pages, from the page at this route.
    Linked(&'a str),
    /// Nowhere: they are words.
    Plain,
}

impl<'a> Sentence<'a> {
    pub(super) fn of(site: &'a Site<'a>, story: &'a NamedNode) -> Option<Self> {
        let label = site.facts.label(story)?;
        Some(Self { site, story, label })
    }

    /// The sentence as Markdown for the page at `route`, in which the
    /// personas and outcomes are links.
    pub(super) fn linked(&self, route: &str) -> String {
        self.written(Names::Linked(route))
    }

    /// The sentence in words alone, for a list.
    pub(super) fn words(&self) -> String { self.written(Names::Plain) }

    fn written(&self, names: Names<'_>) -> String {
        let mut sentence = self.wanted();
        if let Some(who) = self.who(names) {
            sentence = format!("{who}, {sentence}");
        }
        if let Some(why) = self.why(names) {
            sentence.push_str(", so that ");
            sentence.push_str(&why);
        }
        sentence.push('.');
        sentence
    }

    /// `text`, by which the sentence calls `iri`.
    fn name(&self, iri: &NamedNode, text: &str, names: Names<'_>) -> String {
        match (names, self.site.object(iri)) {
            (Names::Linked(route), Some(object)) => {
                format!("**{}**", link(text, route, &object.route))
            },
            (Names::Linked(_), None) => format!("**{}**", cell(text)),
            (Names::Plain, _) => cell(text),
        }
    }

    /// "As a Pilot", or "In the role of Police" when a label may not have an
    /// article.
    fn who(&self, names: Names<'_>) -> Option<String> {
        let facts = self.site.facts;
        let personas: Vec<&NamedNode> =
            facts.nodes(self.story, STORY_PERSONA).collect(); // bounded: one story's facts.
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
        Some(with_articles.map_or_else(
            || {
                let titles: Vec<String> = personas
                    .iter()
                    .map(|persona| {
                        self.name(persona, &facts.title(persona), names)
                    })
                    .collect(); // bounded: one story's facts.
                format!("In the role of {}", listed(&titles, "or"))
            },
            |personas| format!("As {}", listed(&personas, "or")),
        ))
    }

    /// "I want to find a berth", or "I want “Access control”" when the label
    /// may not start with a verb.
    fn wanted(&self) -> String {
        self.site
            .facts
            .english_label(self.story)
            .and_then(phrase)
            .filter(|label| is_action(label))
            .map_or_else(
                || format!("I want “{}”", cell(self.label)),
                |label| format!("I want to {}", cell(&lowered(label))),
            )
    }

    /// What the outcomes make so.
    fn why(&self, names: Names<'_>) -> Option<String> {
        let facts = self.site.facts;
        // bounded: one story's facts.
        let mut told = Vec::new();
        let mut done = Vec::new();
        let mut achieved = Vec::new();
        let mut clauses = Vec::new();
        let mut helped = Vec::new();
        for contributions in Contributions::of(facts, self.story) {
            let aim = contributions.outcome();
            let phrases = contributions.phrases();
            if !phrases.is_empty() {
                told.push(format!(
                    "{} ({})",
                    listed(&phrases, "and"),
                    self.name(aim, &facts.title(aim), names)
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
        if !helped.is_empty() {
            reasons.push(format!(
                "it contributes to {}",
                listed(&helped, "and")
            ));
        }
        (!reasons.is_empty()).then(|| reasons.join(", and that "))
    }
}
