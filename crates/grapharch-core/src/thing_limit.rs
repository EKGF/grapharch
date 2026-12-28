//! What a website has no room for when each thing has a page of its own.
use {crate::limits::THING_ADDRESSES, std::fmt};

/// A limit that the pages of things reached, and what it cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThingLimit {
    /// The things of `classes` classes have no pages: with them the website
    /// would have `wanted` pages of things, and it has room for `room`.
    Pages {
        room:    usize,
        wanted:  usize,
        classes: usize,
        things:  usize,
    },
    /// The pages of `shortened` things show only a part of their facts,
    /// because all pages of a website together hold only so much text.
    Text { shortened: usize },
    /// The IRIs of `things` things have no address that leads to their page.
    Addresses { things: usize },
}

impl ThingLimit {
    /// The stable diagnostic code.
    pub fn code(self) -> &'static str {
        match self {
            Self::Pages { .. } => "things-without-pages",
            Self::Text { .. } => "thing-pages-shortened",
            Self::Addresses { .. } => "thing-addresses-left-out",
        }
    }

    pub(crate) fn suggestion(self) -> &'static str {
        match self {
            Self::Pages { .. } | Self::Text { .. } => {
                "Leave out the pages of things, or of a class of them, that \
                 need none with ga:omitOutput, or publish parts of the \
                 repository as websites of their own"
            },
            Self::Addresses { .. } => {
                "Link to the pages of these things by the address each page has"
            },
        }
    }
}

impl fmt::Display for ThingLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pages { room, wanted, classes, things } => {
                write!(
                    formatter,
                    "the things in the RDF files need {wanted} pages, and the \
                     website has room for {room}; the {things} things of the \
                     {} have no pages, and are documented on the pages of \
                     their files as far as these have room",
                    if *classes == 1 {
                        "largest class".to_owned()
                    } else {
                        format!("{classes} largest classes")
                    }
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
