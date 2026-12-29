//! The readable addresses of things and of their classes.
use {
    grapharch_documentor_support::object_pages::{
        authored::Authored,
        routes::Segment,
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// The first segments of addresses that other parts of a website have.
const RESERVED: [&str; 16] = [
    "adrs",
    "assets",
    "code",
    "data",
    "data-element",
    "iri",
    "outcome",
    "pdf",
    "persona",
    "readme",
    "repository",
    "social-cards",
    "spec",
    "spec-versions",
    "story",
    "uc",
];

/// Several things that want one address.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Clash {
    /// The address, which lists them.
    pub(crate) route: String,
    // bounded: the things of one class.
    pub(crate) of:    Vec<usize>,
}

/// The addresses beneath one page.
#[derive(Debug, Default)]
pub(crate) struct Addresses {
    /// One for each that wants one, in the same order.
    // bounded: the things of one class.
    pub(crate) routes: Vec<String>,
    // bounded: the things of one class.
    pub(crate) clashes: Vec<Clash>,
}

impl Addresses {
    /// Give each of `wanted` its segment beneath `parent`. When several want
    /// one, none of them has it: each gets a part made of its IRI, so that
    /// another thing never changes an address that is in use twice, and the
    /// plain address lists them all. A page that a person wrote keeps its
    /// address.
    pub(crate) fn assign(
        parent: &str,
        authored: &Authored,
        wanted: &[(Segment, &NamedNode)],
    ) -> Self {
        let route =
            |segment: &Segment| format!("{parent}{}/", segment.as_str());
        // bounded: `wanted`.
        let mut groups: BTreeMap<&Segment, Vec<usize>> = BTreeMap::new();
        for (place, (segment, _)) in wanted.iter().enumerate() {
            groups.entry(segment).or_default().push(place);
        }
        // bounded: `wanted`, plain and with a part of the IRI.
        let mut taken: BTreeSet<Segment> =
            groups.keys().map(|segment| (*segment).clone()).collect();
        let mut routes = vec![String::new(); wanted.len()];
        let mut clashes = Vec::new();
        for (segment, of) in groups {
            let plain = route(segment);
            let free = authored.at(&plain).is_none() &&
                !(parent.is_empty() && RESERVED.contains(&segment.as_str()));
            if let ([only], true) = (of.as_slice(), free) {
                routes[*only] = plain;
                continue;
            }
            for place in &of {
                let apart = (0..)
                    .map(|attempt| segment.apart(wanted[*place].1, attempt))
                    .find(|apart| {
                        !taken.contains(apart) &&
                            authored.at(&route(apart)).is_none()
                    })
                    .expect("some address is free");
                routes[*place] = route(&apart);
                taken.insert(apart);
            }
            if free {
                clashes.push(Clash { route: plain, of });
            }
        }
        Self { routes, clashes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assigned(parent: &str, iris: &[&str]) -> Addresses {
        // bounded: a few things.
        let iris: Vec<_> = iris
            .iter()
            .map(|iri| NamedNode::new_unchecked(*iri))
            .collect();
        let wanted: Vec<_> = iris
            .iter()
            .map(|iri| (Segment::named(iri, None), iri))
            .collect();
        Addresses::assign(parent, &Authored::default(), &wanted)
    }

    #[test]
    fn things_with_one_name_are_both_told_apart() {
        let both = assigned("ship/", &[
            "https://harbour.example/north/Anna",
            "https://harbour.example/north/BoLund",
            "https://harbour.example/south/Anna",
        ]);
        assert_eq!(both.routes[1], "ship/bo-lund/");
        assert!(both.routes[0].starts_with("ship/anna-"));
        assert!(both.routes[2].starts_with("ship/anna-"));
        assert_ne!(both.routes[0], both.routes[2]);
        assert_eq!(both.clashes, [Clash {
            route: "ship/anna/".into(),
            of:    vec![0, 2],
        }]);
        // A third does not change them.
        let more = assigned("ship/", &[
            "https://harbour.example/east/Anna",
            "https://harbour.example/north/Anna",
        ]);
        assert_eq!(more.routes[1], both.routes[0]);
    }

    #[test]
    fn a_class_leaves_the_chapters_their_addresses() {
        let data = assigned("", &["https://harbour.example/v#Data"]);
        assert!(data.routes[0].starts_with("data-"));
        assert!(data.clashes.is_empty());
        let thing = assigned("ship/", &["https://harbour.example/Data"]);
        assert_eq!(thing.routes, ["ship/data/"]);
    }
}
