//! Other repositories inside the source directory, such as Git submodules.
use {
    anyhow::Result,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
};

/// Tells which files belong to a repository inside the source directory. Its
/// definitions are about its own website.
pub(in crate::app::quick_build) struct NestedRepositories<'a> {
    source: &'a Path,
    /// Whether a directory is in such a repository.
    // bounded: the directories of the discovered RDF files.
    known: BTreeMap<PathBuf, bool>,
}

impl<'a> NestedRepositories<'a> {
    pub(in crate::app::quick_build) fn of(source: &'a Path) -> Self {
        Self { source, known: BTreeMap::new() }
    }

    pub(in crate::app::quick_build) async fn hold(
        &mut self,
        file: &Path,
    ) -> Result<bool> {
        let mut undecided = Vec::new(); // bounded: components of one path.
        let mut nested = false;
        for directory in file.ancestors().skip(1) {
            if directory == self.source || !directory.starts_with(self.source) {
                break;
            }
            if let Some(known) = self.known.get(directory) {
                nested = *known;
                break;
            }
            undecided.push(directory.to_owned());
            // A directory in a clone, a file in a submodule or a worktree.
            if async_fs_io::try_exists(&directory.join(".git")).await? {
                nested = true;
                break;
            }
        }
        for directory in undecided {
            self.known.insert(directory, nested);
        }
        Ok(nested)
    }
}
