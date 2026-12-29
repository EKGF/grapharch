//! The name of a resource for readers: its label, or else the best that its
//! statements and its IRI give.
use {
    crate::{language_range::LanguageRange, view::RevisionView},
    anyhow::Result,
    oxrdf::{NamedNode, Term},
};

/// The predicates whose value names a resource, the preferred one first.
pub const LABELS: [&str; 5] = [
    "http://www.w3.org/2004/02/skos/core#prefLabel",
    "http://www.w3.org/2000/01/rdf-schema#label",
    "http://www.w3.org/ns/shacl#name",
    "http://purl.org/dc/terms/title",
    "http://purl.org/dc/elements/1.1/title",
];
/// The local names of predicates that identify a resource among others, in
/// any vocabulary; the preferred one first.
const IDENTIFIERS: [&str; 3] = ["slug", "notation", "identifier"];
/// Most characters of an identifier that stands for a name.
const IDENTIFIER_CHARS: usize = 100;

/// A name and the place of its predicate among those that give one.
type Ranked = Option<(usize, String)>;

/// The English name of a resource, as its statements come by. Of equal
/// ones the first counts.
#[derive(Clone, Debug, Default)]
pub struct ResourceName {
    label:      Ranked,
    /// An identifier that reads as a name.
    identifier: Ranked,
    /// An identifier that does not, such as a number.
    code:       Ranked,
}

impl ResourceName {
    /// Whether the value of `predicate` is a label.
    pub fn is_label(predicate: &NamedNode) -> bool {
        LABELS.contains(&predicate.as_str())
    }

    /// Read what is stated about `resource`.
    pub async fn read(
        view: &RevisionView,
        resource: &NamedNode,
    ) -> Result<Self> {
        let mut name = Self::default();
        let mut rows = view.statements(resource).await?;
        while let Some(row) = rows.next().await? {
            if let Term::NamedNode(predicate) = &row["predicate"] {
                name.observe(predicate, &row["value"]);
            }
        }
        Ok(name)
    }

    /// Take `value` when `predicate` names a resource better than what was
    /// found.
    pub fn observe(&mut self, predicate: &NamedNode, value: &Term) {
        let Term::Literal(value) = value else { return };
        if !LanguageRange::english().selects(value) {
            return;
        }
        let text = value.value().trim();
        if let Some(rank) =
            LABELS.iter().position(|label| *label == predicate.as_str())
        {
            Self::prefer(&mut self.label, rank, text);
        } else if let Some(rank) = Self::identifies(predicate) {
            if text.chars().count() > IDENTIFIER_CHARS ||
                text.contains(char::is_control) ||
                NamedNode::new(text).is_ok()
            {
                return;
            }
            let known = if Self::reads(text) {
                &mut self.identifier
            } else {
                &mut self.code
            };
            Self::prefer(known, rank, text);
        }
    }

    fn prefer(known: &mut Ranked, rank: usize, text: &str) {
        if known.as_ref().is_none_or(|(known, _)| rank < *known) {
            *known = Some((rank, text.to_owned()));
        }
    }

    /// The place of `predicate` among those that identify a resource.
    fn identifies(predicate: &NamedNode) -> Option<usize> {
        let local = predicate.as_str().rsplit(['#', '/', ':']).next()?;
        IDENTIFIERS
            .iter()
            .position(|name| local.eq_ignore_ascii_case(name))
    }

    /// The label.
    pub fn label(&self) -> Option<&str> { Self::text(&self.label) }

    /// The label, or else an identifier that reads as a name.
    pub fn stated(&self) -> Option<&str> {
        self.label().or_else(|| Self::text(&self.identifier))
    }

    /// The best name of the resource `iri`; `None` when nothing but the
    /// whole IRI tells what it is.
    pub fn of(&self, iri: &NamedNode) -> Option<String> {
        self.stated()
            .map(str::to_owned)
            .or_else(|| Self::local(iri).map(Self::spaced))
            .or_else(|| Self::text(&self.code).map(str::to_owned))
    }

    fn text(ranked: &Ranked) -> Option<&str> {
        ranked.as_ref().map(|(_, text)| text.as_str())
    }

    /// The last part of `iri` when it is a name.
    pub fn local(iri: &NamedNode) -> Option<&str> {
        iri.as_str()
            .rsplit(['#', '/', ':'])
            .find(|part| !part.is_empty())
            .filter(|part| Self::reads(part))
    }

    /// Whether `text` is a name, and not a number, a hash or a UUID.
    fn reads(text: &str) -> bool {
        let hexadecimal = text.len() >= 8 &&
            text.chars().any(|c| c.is_ascii_digit()) &&
            text.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        !hexadecimal && text.contains(|c: char| c.is_ascii_alphabetic())
    }

    /// `name` as words, where a small letter is followed by a capital or
    /// where an underscore is.
    fn spaced(name: &str) -> String {
        let mut words = String::new();
        let mut small = false;
        for character in name.chars() {
            if character == '_' {
                words.push(' ');
            } else {
                if small && character.is_uppercase() {
                    words.push(' ');
                }
                words.push(character);
            }
            small = character.is_lowercase();
        }
        let words = words.trim();
        if words.is_empty() { name } else { words }.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use {super::*, oxrdf::Literal};

    fn name(statements: &[(&str, &str)]) -> ResourceName {
        let mut name = ResourceName::default();
        for (predicate, value) in statements {
            name.observe(
                &NamedNode::new_unchecked(*predicate),
                &Literal::new_simple_literal(*value).into(),
            );
        }
        name
    }

    fn iri(iri: &str) -> NamedNode { NamedNode::new_unchecked(iri) }

    const UUID: &str = "urn:uuid:5d1e8b30-0001-4f2a-8c11-9a8b7c6d5e01";

    #[test]
    fn the_preferred_english_label_counts() {
        let mut quay = name(&[]);
        quay.observe(
            &iri(LABELS[1]),
            &Literal::new_language_tagged_literal_unchecked("Kade", "nl")
                .into(),
        );
        assert!(quay.label().is_none());
        let quay = name(&[
            (LABELS[3], "Quay title"),
            (LABELS[1], "Quay 4"),
            (LABELS[1], "Quay four"),
            (LABELS[0], " "),
            ("https://harbour.example/v#slug", "quay-4"),
        ]);
        assert_eq!(quay.label(), Some("Quay 4"));
        assert_eq!(quay.of(&iri(UUID)).as_deref(), Some("Quay 4"));
    }

    #[test]
    fn a_resource_without_a_label_has_the_best_other_name() {
        let of = |statements: &[(&str, &str)], of: &str| {
            name(statements).of(&iri(of))
        };
        let slug = ("https://harbour.example/v#slug", "tide-table");
        let notation = (
            "http://www.w3.org/2004/02/skos/core#notation",
            "T-1",
        );
        let number = ("http://purl.org/dc/terms/identifier", "4711");
        let link = ("http://purl.org/dc/terms/identifier", UUID);
        let quay = "https://harbour.example/id/NorthQuay_East";
        // The best identifier of any vocabulary, before the IRI.
        for iri in [UUID, quay] {
            assert_eq!(
                of(&[number, notation, slug], iri).as_deref(),
                Some("tide-table")
            );
        }
        // The last part of the IRI, before a number.
        assert_eq!(
            of(&[number, link], quay).as_deref(),
            Some("North Quay East")
        );
        assert_eq!(of(&[number], UUID).as_deref(), Some("4711"));
        assert_eq!(of(&[link], UUID), None);
        assert_eq!(of(&[], "https://harbour.example/id/12"), None);
    }

    #[test]
    fn codes_in_an_iri_stay_as_they_are() {
        for code in ["US-NY", "ISO3166-1", "AB12CD", "level1"] {
            let iri = iri(&format!("https://harbour.example/{code}"));
            assert_eq!(
                ResourceName::default().of(&iri).as_deref(),
                Some(code)
            );
        }
    }
}
