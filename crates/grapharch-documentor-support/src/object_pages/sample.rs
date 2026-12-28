//! A kind of thing for the tests of what all kinds share.
use super::kind::{ObjectKind, ObjectPart};

/// The people of an invented harbour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Persona;

impl ObjectKind for Persona {
    type Part = Part;

    const DOCUMENTOR: &'static str = "sample";

    fn root(&self) -> &str { "persona/" }

    fn parts(&self) -> &[Part] {
        &[Part::Overview, Part::Stories, Part::Quality]
    }
}

/// The parts of a persona.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Overview,
    Stories,
    Quality,
}

impl ObjectPart for Part {
    const OVERVIEW: Self = Self::Overview;

    fn label(&self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Stories => "Stories",
            Self::Quality => "Quality",
        }
    }

    fn segment(&self) -> &'static str {
        match self {
            Self::Overview => "",
            Self::Stories => "-/stories/",
            Self::Quality => "-/quality/",
        }
    }
}
