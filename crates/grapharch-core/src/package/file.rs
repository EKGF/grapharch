//! One file of a package, and the rule that puts it there.
use {
    super::path::PackagePath,
    crate::original_file::Retained,
    oxrdf::NamedNode,
};

/// Why a file belongs to a use case. What a file says decides first; where
/// it stands decides only when it says nothing that is recognised.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileRule {
    /// The file defines the use case, or a story, an implementation or
    /// another thing that the use case owns.
    Defines,
    /// The file accompanies the use case or something it owns: the query
    /// of an implementation, or the text beside a story.
    Accompanies,
    /// The file says nothing that is recognised, and the use case is
    /// defined in the nearest directory at or above it.
    InDirectory,
}

impl FileRule {
    /// The rules, the one that decides first first.
    pub const ALL: [Self; 3] =
        [Self::Defines, Self::Accompanies, Self::InDirectory];

    /// The local name of the individual of GraphArch that names the rule.
    pub const fn local(self) -> &'static str {
        match self {
            Self::Defines => "DefiningFileRule",
            Self::Accompanies => "CompanionFileRule",
            Self::InDirectory => "DirectoryFileRule",
        }
    }

    /// The rule that the individual with the local name `local` names.
    pub fn of_local(local: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| rule.local() == local)
    }
}

/// One file of a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageFile {
    /// The one identifier of the file.
    pub file:    NamedNode,
    /// Where the file is in the package.
    pub path:    PackagePath,
    /// The rule that puts the file in the package. A file that several
    /// rules put there has the one that decides first.
    pub rule:    FileRule,
    /// The bytes of the file, or only their number when they are left out.
    pub content: Retained,
}

impl PackageFile {
    /// Whether the package has the bytes of the file. A file above the size
    /// of one file is named in the package without them.
    pub const fn is_kept(&self) -> bool {
        matches!(self.content, Retained::Kept(_))
    }

    /// The bytes that the file adds to the package.
    pub const fn bytes(&self) -> u64 {
        match &self.content {
            Retained::Kept(content) => content.size,
            Retained::LeftOut { .. } => 0,
        }
    }

    /// Whether the file says something that is recognised. A file that does
    /// not is in the package only because of where it stands, so its author
    /// may not expect that it is handed out.
    pub fn is_recognised(&self) -> bool { self.rule != FileRule::InDirectory }
}
