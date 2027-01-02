//! How a use case is packaged: one of the three values of
//! `use-case:Packaging`.
use super::terms::USE_CASE;

/// How a use case is packaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Packaging {
    /// In the package of its parent, without a package of its own.
    WithParentOnly,
    /// In the package of its parent, and in a package of its own.
    WithParentAndAlone,
    /// In a package of its own only.
    Alone,
}

impl Packaging {
    /// The three ways.
    pub const ALL: [Self; 3] =
        [Self::WithParentOnly, Self::WithParentAndAlone, Self::Alone];

    const fn local(self) -> &'static str {
        match self {
            Self::WithParentOnly => "PackagingWithParentOnly",
            Self::WithParentAndAlone => "PackagingWithParentAndAlone",
            Self::Alone => "PackagingAlone",
        }
    }

    /// The individual of the Use Case Ontology that names this way.
    pub fn iri(self) -> String { format!("{USE_CASE}{}", self.local()) }

    /// The way that `iri` names, if it names one.
    pub fn of_iri(iri: &str) -> Option<Self> {
        let local = iri.strip_prefix(USE_CASE)?;
        Self::ALL.into_iter().find(|way| way.local() == local)
    }

    /// Whether the use case is an included part: its files are in the
    /// package of its parent.
    pub const fn with_parent(self) -> bool {
        matches!(
            self,
            Self::WithParentOnly | Self::WithParentAndAlone
        )
    }

    /// Whether the use case has a package of its own.
    pub const fn alone(self) -> bool {
        matches!(self, Self::WithParentAndAlone | Self::Alone)
    }

    /// What the way is called in a sentence.
    pub const fn name(self) -> &'static str {
        match self {
            Self::WithParentOnly => "with its parent only",
            Self::WithParentAndAlone => "with its parent and alone",
            Self::Alone => "alone",
        }
    }
}
