//! One part of a packaged use case, or of a part that is inside the package.
use {super::ekgid::Ekgid, oxrdf::NamedNode};

/// Where a part stands to a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PartStanding {
    /// Its files are inside the package.
    Included,
    /// It is packaged alone: the package stops here, and can depend on the
    /// package of the part, if that has one.
    Separate,
    /// It is packaged with its parent, but is not inside: without an EKGID
    /// that identifies it and nothing else, no package can name it.
    LeftOut,
}

/// One part of a package: a use case below the packaged one that is
/// reached through included parts only.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PackagePart {
    /// The use case that is the part.
    pub use_case: NamedNode,
    /// Where it stands to the package.
    pub standing: PartStanding,
}

impl PackagePart {
    /// Whether the files of the part are inside the package.
    pub fn is_included(&self) -> bool {
        self.standing == PartStanding::Included
    }

    /// The EKGID of the part. An included part always has one.
    pub fn ekgid(&self) -> Option<Ekgid> { Ekgid::of(&self.use_case) }
}
