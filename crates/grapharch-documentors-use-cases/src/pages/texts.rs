//! Which of its texts names a thing, and which describe it.
use {
    super::{
        facts::{Facts, anonymous},
        long::Long,
        text::first_words,
        vocabulary::{
            BUSINESS_TERM,
            DESCRIPTIONS,
            LABELS,
            MANIFESTATION,
            PREFERRED_MANIFESTATION,
            SLUG,
            SUBTITLE,
        },
    },
    grapharch_core::MARKDOWN_DESCRIPTION,
    oxrdf::{Literal, NamedNode, Term},
};

/// How well readers of these pages can read a text, best first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    English,
    /// The English of one country.
    Regional,
    /// It does not say what language it is.
    Unsaid,
    Other,
}

impl Fit {
    fn of(literal: &Literal) -> Self {
        match literal.language() {
            None => Self::Unsaid,
            Some("en") => Self::English,
            Some(language) if language.starts_with("en-") => Self::Regional,
            Some(_) => Self::Other,
        }
    }
}

/// Whether a text is English, or does not say what language it is.
pub(super) fn is_english(literal: &Literal) -> bool {
    Fit::of(literal) != Fit::Other
}

impl Facts {
    pub(super) fn literals<'a>(
        &'a self,
        subject: &NamedNode,
        property: &str,
    ) -> impl Iterator<Item = &'a Literal> + use<'a> {
        self.terms(subject, property).iter().filter_map(|term| {
            match term {
                Term::Literal(value) => Some(value),
                _ => None,
            }
        })
    }

    /// The best text of `property`: English, else without a language, else
    /// in any language.
    pub(super) fn text(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Option<&str> {
        self.best(subject, property).map(Literal::value)
    }

    pub(super) fn best(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> Option<&Literal> {
        self.literals(subject, property)
            .filter(|value| !value.value().trim().is_empty())
            .min_by_key(|value| Fit::of(value))
    }

    /// Every text of `property` in the language of the best one, and then
    /// those without a language.
    fn texts(
        &self,
        subject: &NamedNode,
        property: &str,
    ) -> impl Iterator<Item = &str> {
        let language = self.best(subject, property).map(Literal::language);
        let of = move |language: Option<&str>| {
            self.literals(subject, property)
                .filter(|value| !value.value().trim().is_empty())
                .filter(move |value| value.language() == language)
                .map(Literal::value)
                .collect::<Vec<_>>() // bounded: one property's texts.
        };
        let mut found = Vec::new(); // bounded: one property's texts.
        if let Some(language) = language {
            found.extend(of(language));
            if language.is_some() {
                found.extend(of(None));
            }
        }
        found.into_iter()
    }

    fn first(&self, subject: &NamedNode, properties: &[&str]) -> Option<&str> {
        properties
            .iter()
            .find_map(|property| self.text(subject, property))
    }

    pub(super) fn label(&self, subject: &NamedNode) -> Option<&str> {
        self.first(subject, &LABELS).map(str::trim)
    }

    /// The label, when it is English or does not say what language it is.
    pub(super) fn english_label(&self, subject: &NamedNode) -> Option<&str> {
        let label = self.label(subject)?;
        LABELS
            .iter()
            .flat_map(|property| self.literals(subject, property))
            .any(|literal| {
                literal.value().trim() == label && is_english(literal)
            })
            .then_some(label)
    }

    /// The label, else the one of the term that names a data element.
    pub(super) fn named(&self, subject: &NamedNode) -> Option<String> {
        self.label(subject)
            .or_else(|| {
                [BUSINESS_TERM, PREFERRED_MANIFESTATION, MANIFESTATION]
                    .iter()
                    .find_map(|property| {
                        self.nodes(subject, property)
                            .find_map(|term| self.label(term))
                    })
            })
            .map(|label| label.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// The name, else a readable form of the IRI's last part; shortened when
    /// it is very long.
    pub(super) fn title(&self, subject: &NamedNode) -> String {
        Long(&self.whole_title(subject)).short()
    }

    fn whole_title(&self, subject: &NamedNode) -> String {
        self.named(subject).unwrap_or_else(|| {
            if let Some(slug) = self.text(subject, SLUG) {
                return slug.replace(['-', '_'], " ");
            }
            // The identity of a blank node is not in its source.
            if anonymous(subject) {
                return self.description(subject).map_or_else(
                    || "Unnamed".to_owned(),
                    |text| {
                        let (words, cut) = first_words(text, 60);
                        if cut { format!("{words}…") } else { words }
                    },
                );
            }
            let iri = subject.as_str();
            let local = iri
                .rsplit(['#', '/', ':'])
                .find(|part| !part.is_empty())
                .unwrap_or(iri);
            // An identifier is not words.
            if local.contains(|c: char| c.is_ascii_digit()) {
                local.to_owned()
            } else {
                local.replace(['-', '_'], " ")
            }
        })
    }

    pub(super) fn subtitle(&self, subject: &NamedNode) -> Option<&str> {
        self.text(subject, SUBTITLE)
    }

    /// The Markdown description, if any.
    pub(super) fn markdown(&self, subject: &NamedNode) -> Option<&str> {
        self.text(subject, MARKDOWN_DESCRIPTION)
    }

    /// Every plain description, best first.
    pub(super) fn descriptions(
        &self,
        subject: &NamedNode,
    ) -> impl Iterator<Item = &str> {
        DESCRIPTIONS
            .iter()
            .flat_map(|property| self.texts(subject, property))
    }

    /// The best plain description, if any.
    pub(super) fn description(&self, subject: &NamedNode) -> Option<&str> {
        self.first(subject, &DESCRIPTIONS)
    }
}
