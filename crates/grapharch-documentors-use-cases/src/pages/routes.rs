//! Readable routes that never collide and never change with an unrelated
//! edit.
use {
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::collections::BTreeMap,
};

/// The route of the Use cases chapter.
pub(super) const ROOT: &str = "uc/";
/// The route segment of a use case without a stereotype.
pub(super) const NO_STEREOTYPE: &str = "use-case";

/// One route segment: lower-case ASCII words joined by hyphens.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Segment(String);

impl Segment {
    /// The segment `slug` or `title` spells, else the name in the IRI, else
    /// one that only identifies the IRI.
    pub(super) fn of(
        slug: Option<&str>,
        title: Option<&str>,
        iri: &NamedNode,
    ) -> Self {
        slug.into_iter()
            .chain(title)
            .find_map(Self::spelled)
            .or_else(|| Self::spelled(&words(local_name(iri)?)))
            .unwrap_or_else(|| Self(digest(iri)))
    }

    fn spelled(text: &str) -> Option<Self> {
        let words = text
            .to_lowercase()
            .split(|character: char| !character.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>() // bounded: one literal.
            .join("-");
        let end = words.len().min(80);
        let words = words[..end].trim_end_matches('-');
        (!words.is_empty()).then(|| Self(words.to_owned()))
    }

    pub(super) fn as_str(&self) -> &str { &self.0 }

    /// This name with the one of what it belongs to in front.
    pub(super) fn after(&self, owner: &str) -> Self {
        Self(format!("{owner}-{}", self.0))
    }
}

/// The last part of `iri` when it is a name; an identifier, such as a hash
/// or a UUID, is not.
fn local_name(iri: &NamedNode) -> Option<&str> {
    let name = iri
        .as_str()
        .rsplit(['#', '/', ':'])
        .find(|part| !part.is_empty())?;
    let hexadecimal = name.len() >= 8 &&
        name.chars().any(|c| c.is_ascii_digit()) &&
        name.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    (!hexadecimal && name.contains(|c: char| c.is_ascii_alphabetic()))
        .then_some(name)
}

/// `name` with a space where a new word starts with a capital letter.
fn words(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect(); // bounded: one IRI.
    let mut words = String::new();
    for (index, character) in characters.iter().enumerate() {
        if index > 0 && character.is_uppercase() {
            let next_is_lower =
                characters.get(index + 1).is_some_and(|c| c.is_lowercase());
            let previous = characters[index - 1];
            if !previous.is_uppercase() || next_is_lower {
                words.push(' ');
            }
        }
        words.push(*character);
    }
    words
}

/// Eight hexadecimal digits that identify `iri`.
fn digest(iri: &NamedNode) -> String {
    hex::encode(Sha256::digest(iri.as_str().as_bytes()))[..8].to_owned()
}

/// The segments given out beneath one parent route.
#[derive(Default)]
pub(super) struct Segments {
    // bounded: one per use case or story.
    taken: BTreeMap<Segment, NamedNode>,
}

impl Segments {
    /// Give `iri` its `wanted` segment. The first resource, in IRI order,
    /// keeps a segment several want; each other one has its own identity
    /// appended, and the resource that kept the segment is returned.
    pub(super) fn assign(
        &mut self,
        wanted: Segment,
        iri: &NamedNode,
    ) -> (Segment, Option<NamedNode>) {
        let Some(owner) = self.taken.get(&wanted).cloned() else {
            self.taken.insert(wanted.clone(), iri.clone());
            return (wanted, None);
        };
        let own = Segment(format!("{}-{}", wanted.0, digest(iri)));
        self.taken.insert(own.clone(), iri.clone());
        (own, Some(owner))
    }
}

/// The relative link from the page at `from` to the site path `to`.
pub(super) fn relative(from: &str, to: &str) -> String {
    let from: Vec<&str> =
        from.split('/').filter(|part| !part.is_empty()).collect(); // bounded: one route.
    let to_parts: Vec<&str> = to.split('/').collect(); // bounded: one route.
    let shared = from
        .iter()
        .zip(&to_parts[..to_parts.len().saturating_sub(1)])
        .take_while(|(left, right)| left == right)
        .count();
    format!(
        "{}{}",
        "../".repeat(from.len() - shared),
        to_parts[shared..].join("/")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_words_and_collisions_stay_distinct() {
        let iri = |name: &str| NamedNode::new_unchecked(format!("urn:{name}"));
        let segment = |text| Segment::of(Some(text), None, &iri("x"));
        assert_eq!(
            segment("Berth  Planning!").as_str(),
            "berth-planning"
        );
        assert_eq!(
            Segment::of(None, Some("Quay & crane"), &iri("x")).as_str(),
            "quay-crane"
        );
        // The IRI's own name comes before a hash of it.
        for (iri, spelled) in [
            (
                "https://harbour.example/id/LoadingArea",
                "loading-area",
            ),
            (
                "https://harbour.example/ontology#KYCCheck2",
                "kyc-check2",
            ),
            ("urn:harbour:tide-tables", "tide-tables"),
        ] {
            let iri = NamedNode::new_unchecked(iri);
            assert_eq!(
                Segment::of(None, Some("港"), &iri).as_str(),
                spelled
            );
        }
        for iri in [
            "https://harbour.example/id/3f2a9c1e-77aa-4b1e-9d1c-0a1b2c3d4e5f",
            "https://harbour.example/id/1234",
            "https://harbour.example/id/港",
        ] {
            let iri = NamedNode::new_unchecked(iri);
            assert_eq!(
                Segment::of(None, None, &iri).as_str(),
                digest(&iri)
            );
        }
        let mut segments = Segments::default();
        assert_eq!(
            segments.assign(segment("berth"), &iri("a")),
            (segment("berth"), None)
        );
        let (second, owner) = segments.assign(segment("berth"), &iri("b"));
        assert!(second.as_str().starts_with("berth-"));
        assert_eq!(owner, Some(iri("a")));
    }

    #[test]
    fn links_are_relative_to_the_page() {
        assert_eq!(
            relative("uc/area/berths/", "uc/area/customs/index.md"),
            "../customs/index.md"
        );
        assert_eq!(
            relative("uc/area/berths/", "uc/area/berths/index.md"),
            "index.md"
        );
        assert_eq!(
            relative("uc/", "data/elements/x/index.md"),
            "../data/elements/x/index.md"
        );
        assert_eq!(
            relative("uc/area/berths/", "uc/index.md"),
            "../../index.md"
        );
    }
}
