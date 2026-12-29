//! A mistake in how a file describes a resource of GraphArch: which setting
//! it is about, what is wrong with it, and what to write instead. In the
//! project's own configuration it ends the build. The message then starts
//! with the file and the line.
use {
    crate::{
        namespace::{NAMESPACE, term},
        setting::Setting,
    },
    oxrdf::{NamedNode, Term},
    std::fmt,
};

/// Most characters of a text that a message shows.
const SHOWN: usize = 80;
/// The prefixes that everyone knows, so that a message can use them.
const PREFIXES: [(&str, &str); 6] = [
    ("ga", NAMESPACE),
    ("dct", "http://purl.org/dc/terms/"),
    ("owl", "http://www.w3.org/2002/07/owl#"),
    ("rdfs", "http://www.w3.org/2000/01/rdf-schema#"),
    ("skos", "http://www.w3.org/2004/02/skos/core#"),
    ("xsd", "http://www.w3.org/2001/XMLSchema#"),
];

/// A mistake in the description of one resource.
#[derive(Clone, Debug)]
pub struct Mistake {
    pub(crate) subject: NamedNode,
    /// The rest of a sentence about the resource.
    reason:             String,
    /// What to write instead, as a sentence without its period.
    remedy:             String,
    /// The statements that are wrong; none when a setting is missing. One
    /// without a value stands for each statement with that property.
    // bounded: what the files of a project state of one subject.
    pub(crate) stated: Vec<(NamedNode, Option<Term>)>,
}

impl Mistake {
    /// `reason` is the rest of a sentence about `subject`, such as `has no
    /// ga:order`; `remedy` is a sentence without its period.
    pub fn new(
        subject: &NamedNode,
        reason: impl Into<String>,
        remedy: impl Into<String>,
    ) -> Self {
        Self {
            subject: subject.clone(),
            reason:  reason.into(),
            remedy:  remedy.into(),
            stated:  Vec::new(),
        }
    }

    /// It is in the statements of the GraphArch property `name`.
    pub fn at(self, name: &str) -> Self { self.stated_by(&term(name), None) }

    /// It is in the statement that `name` has this value.
    pub fn at_value(self, name: &str, value: &Term) -> Self {
        self.stated_by(&term(name), Some(value.clone()))
    }

    fn stated_by(mut self, predicate: &NamedNode, value: Option<Term>) -> Self {
        self.stated.push((predicate.clone(), value));
        self
    }

    /// The setting `name` is missing.
    pub fn missing(subject: &NamedNode, name: &str) -> Self {
        Self::new(
            subject,
            format!("has no {}", Setting::introduced(name)),
            format!("Add it{}", Setting::example(name)),
        )
    }

    /// `predicate` has these values, and can have one.
    pub fn several(
        subject: &NamedNode,
        predicate: &NamedNode,
        values: impl IntoIterator<Item = Term>,
    ) -> Self {
        let mistake = Self::new(
            subject,
            format!("has more than one {}", Named(predicate)),
            "Keep one of them",
        );
        values.into_iter().fold(mistake, |mistake, value| {
            mistake.stated_by(predicate, Some(value))
        })
    }

    /// The setting `name` has an identifier where it needs text.
    pub fn needs_text(subject: &NamedNode, name: &str, value: &Term) -> Self {
        Self::new(
            subject,
            format!(
                "has the ga:{name} {}, which is an identifier and not text",
                Value(value)
            ),
            format!("Write text{}", Setting::example(name)),
        )
        .at_value(name, value)
    }

    /// The setting `name` has text where it needs an identifier.
    pub fn needs_identifier(
        subject: &NamedNode,
        name: &str,
        value: &Term,
    ) -> Self {
        Self::new(
            subject,
            format!(
                "has the ga:{name} {}, which is not an identifier",
                Value(value)
            ),
            format!(
                "Write an identifier without quotes{}",
                Setting::example(name)
            ),
        )
        .at_value(name, value)
    }

    /// The setting `name` has a value that is not `needed`, such as `a whole
    /// number`.
    pub fn is_not(
        subject: &NamedNode,
        name: &str,
        value: &Term,
        needed: &str,
    ) -> Self {
        Self::new(
            subject,
            format!(
                "has the ga:{name} {}, which is not {needed}",
                Value(value)
            ),
            format!("Write {needed}{}", Setting::example(name)),
        )
        .at_value(name, value)
    }

    /// The setting `name` names a resource that no file describes as one of
    /// `class`.
    pub fn undescribed(
        subject: &NamedNode,
        name: &str,
        value: &NamedNode,
        class: &str,
    ) -> Self {
        let value = Term::NamedNode(value.clone());
        Self::new(
            subject,
            format!(
                "has the ga:{name} {}, which no file describes as a ga:{class}",
                Value(&value)
            ),
            format!(
                "Correct the identifier, or describe it with `{value} a \
                 ga:{class}`"
            ),
        )
        .at_value(name, &value)
    }

    /// The setting `name` names something that GraphArch cannot use for it.
    pub fn unknown(
        subject: &NamedNode,
        name: &str,
        value: &NamedNode,
        known: &str,
    ) -> Self {
        let value = Term::NamedNode(value.clone());
        Self::new(
            subject,
            format!(
                "has the ga:{name} {}, which GraphArch cannot use here",
                Value(&value)
            ),
            format!("Write {known}"),
        )
        .at_value(name, &value)
    }

    pub(crate) fn reason(&self) -> &str { &self.reason }

    pub(crate) fn remedy(&self) -> &str { &self.remedy }
}

impl fmt::Display for Mistake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "it {}. {}", self.reason, self.remedy)
    }
}

impl std::error::Error for Mistake {}

/// An identifier as a file writes it: with a prefix that everyone knows, or
/// in full.
pub(crate) struct Named<'a>(pub(crate) &'a NamedNode);

impl fmt::Display for Named<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (prefix, namespace) in PREFIXES {
            if let Some(name) = self.0.as_str().strip_prefix(namespace) &&
                !name.is_empty() &&
                name.chars().all(|c| c.is_alphanumeric() || c == '-')
            {
                return write!(formatter, "{prefix}:{name}");
            }
        }
        write!(formatter, "{}", self.0)
    }
}

/// A value as a file writes it, not too long.
pub(crate) struct Value<'a>(pub(crate) &'a Term);

impl fmt::Display for Value<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            Term::NamedNode(node) => return Named(node).fmt(formatter),
            Term::Literal(text) => text,
            other => return write!(formatter, "{other}"),
        };
        if text.datatype() == oxrdf::vocab::xsd::INTEGER ||
            text.datatype() == oxrdf::vocab::xsd::BOOLEAN
        {
            return formatter.write_str(text.value());
        }
        let line = text.value().split_whitespace().collect::<Vec<_>>(); // bounded: one value.
        let line = line.join(" ");
        let shown: String = line.chars().take(SHOWN).collect();
        let more = if shown.len() < line.len() { "…" } else { "" };
        write!(formatter, "\"{shown}{more}\"")
    }
}

#[cfg(test)]
mod tests {
    use {super::*, oxrdf::Literal};

    fn harbour(name: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("urn:harbour:{name}"))
    }

    #[test]
    fn a_message_says_what_to_write() {
        let subject = harbour("quay");
        let first = Term::from(Literal::new_simple_literal("first"));
        for (mistake, message) in [
            (
                Mistake::missing(&subject, "order"),
                "it has no ga:order, which says where it comes among the \
                 others. Add it, for example `ga:order 10`",
            ),
            (
                Mistake::is_not(&subject, "order", &first, "a whole number"),
                "it has the ga:order \"first\", which is not a whole number. \
                 Write a whole number, for example `ga:order 10`",
            ),
            (
                Mistake::undescribed(
                    &subject,
                    "component",
                    &harbour("crane"),
                    "Component",
                ),
                "it has the ga:component <urn:harbour:crane>, which no file \
                 describes as a ga:Component. Correct the identifier, or \
                 describe it with `<urn:harbour:crane> a ga:Component`",
            ),
        ] {
            assert_eq!(mistake.to_string(), message);
        }
    }
}
