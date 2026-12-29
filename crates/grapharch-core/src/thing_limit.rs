//! What a website has no room for when each thing has a page of its own.
use {crate::limits::THING_ADDRESSES, oxrdf::NamedNode, std::fmt};

/// Most classes that one issue names.
const MAX_NAMED: usize = 20;

/// A class whose things have no pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitedClass {
    pub iri:    NamedNode,
    /// How many things of the class have no page.
    pub things: usize,
}

/// A limit that the pages of things reached, and what it cost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThingLimit {
    /// The things of `classes` have no pages: with them the website would
    /// have `wanted` pages of things, and it has room for `room`.
    Pages {
        room:    usize,
        wanted:  usize,
        // bounded: the classes of the RDF files.
        classes: Vec<LimitedClass>,
    },
    /// The things of `classes` have no pages, because the website has no room
    /// for even a short text about each thing.
    Crowded {
        // bounded: the classes of the RDF files.
        classes: Vec<LimitedClass>,
    },
    /// The pages of `shortened` things show only a part of their facts,
    /// because all pages of a website together hold only so much text.
    Text { shortened: usize },
    /// The IRIs of `things` things have no address that leads to their page.
    Addresses { things: usize },
}

impl ThingLimit {
    /// The stable diagnostic code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Pages { .. } | Self::Crowded { .. } => "things-without-pages",
            Self::Text { .. } => "thing-pages-shortened",
            Self::Addresses { .. } => "thing-addresses-left-out",
        }
    }

    pub(crate) fn suggestion(&self) -> &'static str {
        match self {
            Self::Pages { .. } | Self::Crowded { .. } | Self::Text { .. } => {
                "Leave out the pages of things, or of a class of them, that \
                 need none with ga:omitOutput, or publish parts of the \
                 repository as websites of their own"
            },
            Self::Addresses { .. } => {
                "Link to the pages of these things by the address each page has"
            },
        }
    }

    /// The classes, those with the most things first.
    fn named(classes: &[LimitedClass]) -> String {
        let mut classes: Vec<_> = classes.iter().collect(); // bounded: as `classes`.
        classes.sort_by(|left, right| {
            right
                .things
                .cmp(&left.things)
                .then(left.iri.cmp(&right.iri))
        });
        let more = classes.len().saturating_sub(MAX_NAMED);
        let others: usize = classes
            .iter()
            .skip(MAX_NAMED)
            .map(|class| class.things)
            .sum();
        let mut named: Vec<_> = classes
            .iter()
            .take(MAX_NAMED)
            .map(|class| format!("{} ({})", class.iri, class.things))
            .collect(); // bounded: MAX_NAMED and one more.
        if more > 0 {
            named.push(format!("{more} smaller classes ({others})"));
        }
        named.join(", ")
    }
}

impl fmt::Display for ThingLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pages { room, wanted, classes } => {
                write!(
                    formatter,
                    "the things in the RDF files need {wanted} pages, and the \
                     website has room for {room}; the things of these classes \
                     have none: {}. The pages of their files document as many \
                     of them as fit, and another issue for each file that has \
                     too many counts the others",
                    Self::named(classes)
                )
            },
            Self::Crowded { classes } => {
                write!(
                    formatter,
                    "the pages of the website together hold as much text as \
                     one website may, even with a short text about each \
                     thing; the things of these classes have no pages: {}. \
                     The page of each file counts those it describes",
                    Self::named(classes)
                )
            },
            Self::Text { shortened } => {
                write!(
                    formatter,
                    "the pages of {shortened} things show only a part of \
                     their facts, because the pages of the website together \
                     hold as much text as one website may"
                )
            },
            Self::Addresses { things } => {
                write!(
                    formatter,
                    "the IRIs of {things} things have no address under /iri/ \
                     that leads to their page: such an address has at most \
                     200 bytes, and a website has at most {THING_ADDRESSES}"
                )
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LimitedClass, ThingLimit};

    fn class(name: &str, things: usize) -> LimitedClass {
        LimitedClass {
            iri: oxrdf::NamedNode::new_unchecked(format!(
                "https://harbour.example/v#{name}"
            )),
            things,
        }
    }

    fn message(classes: Vec<LimitedClass>) -> String {
        ThingLimit::Pages { room: 10, wanted: 90, classes }.to_string()
    }

    #[test]
    fn the_classes_without_pages_are_named_with_their_things() {
        let text = message(vec![class("Berth", 30), class("Ship", 50)]);
        assert!(
            text.contains(
                "have none: <https://harbour.example/v#Ship> (50), \
                 <https://harbour.example/v#Berth> (30). The pages"
            ),
            "{text}"
        );
    }

    #[test]
    fn many_classes_are_counted_after_the_largest() {
        let classes = (1..=23).map(|size| class(&format!("C{size}"), size));
        let text = message(classes.collect());
        assert!(text.contains("#C4> (4), 3 smaller classes (6). The pages"));
        assert!(!text.contains("#C3>"), "{text}");
    }
}
