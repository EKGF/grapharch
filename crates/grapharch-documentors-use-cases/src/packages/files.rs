//! Which use cases each kept file belongs to. What a file says decides
//! first; where it stands decides only when it says nothing that is
//! recognised.
use {
    grapharch_core::{
        original_file::Retained,
        package::{FileRule, PackagePath},
    },
    oxrdf::NamedNode,
    std::collections::{BTreeMap, BTreeSet},
};

/// One file whose original bytes the build has, or only their number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct KeptFile {
    pub(super) file:    NamedNode,
    pub(super) path:    PackagePath,
    pub(super) content: Retained,
}

/// What the files say about the use cases, by the path of each file in the
/// repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FileFacts {
    // bounded: the files that one build keeps, in each map.
    /// The use cases each file defines, or defines a story, an
    /// implementation or another owned thing of.
    pub(super) defines:     BTreeMap<String, BTreeSet<NamedNode>>,
    /// The use cases each companion file belongs to.
    pub(super) accompanies: BTreeMap<String, BTreeSet<NamedNode>>,
    /// The use cases each directory defines. The top directory of the
    /// sources is not among them: a use case that is defined there has no
    /// directory of its own.
    pub(super) directories: BTreeMap<String, BTreeSet<NamedNode>>,
}

impl FileFacts {
    /// The use cases that the file at `path` belongs to, with the rule that
    /// says so. A file that defines several use cases belongs to each of
    /// them, whole; so does a file in a directory that defines several. A
    /// file without a use case at or above it belongs to none.
    pub(super) fn owners(
        &self,
        path: &PackagePath,
    ) -> Option<(FileRule, &BTreeSet<NamedNode>)> {
        if let Some(owners) = self.defines.get(path.as_str()) {
            return Some((FileRule::Defines, owners));
        }
        if let Some(owners) = self.accompanies.get(path.as_str()) {
            return Some((FileRule::Accompanies, owners));
        }
        path.directories()
            .find_map(|directory| self.directories.get(directory))
            .map(|owners| (FileRule::InDirectory, owners))
    }
}
