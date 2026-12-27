//! Identifies the files of a pinned commit, which are written out in a
//! directory that is in no repository.
use {
    super::checkout::{Checkout, portable},
    crate::git::RepositoryOrigin,
    anyhow::{Context, Result},
    async_trait::async_trait,
    grapharch_core::file_identity::{
        FileIdentifier,
        FileScope,
        IdentifiedFile,
    },
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

/// The files of one commit, at their paths beneath one directory.
pub struct PinnedTree {
    /// The canonical path of the directory.
    root:  PathBuf,
    scope: FileScope,
}

impl PinnedTree {
    /// The files that `project` takes from the repository `origin`, written
    /// out in `root`.
    pub async fn of(
        project: &NamedNode,
        origin: &RepositoryOrigin,
        root: &Path,
    ) -> Result<Self> {
        Ok(Self {
            root:  async_fs_io::canonicalize(root).await?,
            scope: match origin.url() {
                Some(url) => FileScope::Repository(url.clone()),
                None => FileScope::without_address(project, origin.as_str()),
            },
        })
    }
}

#[async_trait]
impl FileIdentifier for PinnedTree {
    async fn identify(&self, file: &Path) -> Result<IdentifiedFile> {
        let name = file.file_name().map(Path::new).unwrap_or(file);
        let place = Checkout::place(file).await?;
        let path = place.strip_prefix(&self.root).with_context(|| {
            format!("{} is not in the pinned commit", name.display())
        })?;
        let path = portable(path)?;
        Ok(IdentifiedFile { iri: self.scope.file(&path), path })
    }
}
