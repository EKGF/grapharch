//! Readable routes that never collide and never change with an unrelated
//! edit.
use {
    super::{authored::Authored, kind::ObjectKind},
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::collections::BTreeMap,
};

/// One route segment: lower-case ASCII words joined by hyphens.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Segment(String);

impl Segment {
    /// The segment `slug` or `title` spells, else the name in the IRI, else
    /// one that only identifies the IRI.
    pub fn of(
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

    /// The segment the name in the IRI spells, else the one `title` does,
    /// else one that only identifies the IRI. A changed title leaves the
    /// address of a thing with a name as it is.
    pub fn named(iri: &NamedNode, title: Option<&str>) -> Self {
        local_name(iri)
            .and_then(|name| Self::spelled(&words(name)))
            .unwrap_or_else(|| Self::of(None, title, iri))
    }

    /// This segment with a part that tells `iri` from other things with the
    /// same name; `attempt` gives another part when that one is taken.
    pub fn apart(&self, iri: &NamedNode, attempt: usize) -> Self {
        let digest = match attempt {
            0 => hexadecimal(iri.as_str()),
            more => hexadecimal(&format!("{}\n{more}", iri.as_str())),
        };
        Self(format!("{}-{}", self.0, &digest[..8]))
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

    /// The segment without a slash.
    pub fn as_str(&self) -> &str { &self.0 }

    /// This name with the one of what it belongs to in front.
    pub fn after(&self, owner: &str) -> Self {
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
    hexadecimal(iri.as_str())[..8].to_owned()
}

fn hexadecimal(identity: &str) -> String {
    hex::encode(Sha256::digest(identity.as_bytes()))
}

/// Where a thing is published, and what has the address it wanted.
#[derive(Debug, PartialEq, Eq)]
pub struct Address {
    /// The address it has.
    pub route: String,
    /// The other thing that has the address.
    pub thing: Option<NamedNode>,
    /// The authored file that has it, and the address itself.
    pub page:  Option<(String, String)>,
}

/// The segments given out beneath one parent route.
#[derive(Default)]
pub struct Segments {
    // bounded: one per thing.
    taken: BTreeMap<Segment, NamedNode>,
}

impl Segments {
    /// Give the thing `iri` of `kind` its `wanted` segment beneath the route
    /// `parent`. An authored page always keeps its address, and of several
    /// things the first keeps the one they all want; each other one has the
    /// digest of its `identity` appended.
    pub fn assign(
        &mut self,
        authored: &Authored,
        (kind, parent): (impl ObjectKind, &str),
        wanted: Segment,
        iri: &NamedNode,
        identity: &str,
    ) -> Address {
        let route = |segment: &Segment| format!("{parent}{}/", segment.0);
        let first = route(&wanted);
        let thing = self.taken.get(&wanted).cloned();
        let page = authored
            .within(kind, &first)
            .map(|path| (path.to_owned(), first));
        let mut segment = wanted.clone();
        let mut attempt = 0;
        while self.taken.contains_key(&segment) ||
            authored.within(kind, &route(&segment)).is_some()
        {
            let digest = match attempt {
                0 => hexadecimal(identity),
                // Two things may have nothing that tells them apart.
                more => hexadecimal(&format!("{identity}\n{more}")),
            };
            segment = Segment(format!("{}-{}", wanted.0, &digest[..8]));
            attempt += 1;
        }
        let route = route(&segment);
        self.taken.insert(segment, iri.clone());
        Address { route, thing, page }
    }
}

/// The relative link from the page at `from` to the site path `to`.
pub fn relative(from: &str, to: &str) -> String {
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
    use super::{super::sample::Persona, *};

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
        let authored = Authored::of(&[("persona/mate/", "persona/mate.md")]);
        let mut assign = |name, by| {
            let by = iri(by);
            segments.assign(
                &authored,
                (Persona, "persona/"),
                segment(name),
                &by,
                by.as_str(),
            )
        };
        assert_eq!(assign("berth", "a"), Address {
            route: "persona/berth/".into(),
            thing: None,
            page:  None,
        });
        let second = assign("berth", "b");
        assert!(second.route.starts_with("persona/berth-"));
        assert_eq!(second.thing, Some(iri("a")));
        // Nothing tells these two apart, yet each has an address.
        assert_ne!(assign("berth", "b").route, second.route);
        let moved = assign("mate", "c");
        assert!(moved.route.starts_with("persona/mate-"));
        assert_eq!(
            moved.page,
            Some(("persona/mate.md".into(), "persona/mate/".into()))
        );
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
