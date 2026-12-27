//! One repository that is checked out on this machine.
use {
    super::spelling::Spelling,
    crate::git::RepositoryOrigin,
    anyhow::{Context, Result, bail},
    std::path::{Component, Path, PathBuf},
};

/// One repository, or a directory outside any.
pub(super) struct Checkout {
    /// Its canonical path, which is never published.
    pub(super) root:   PathBuf,
    pub(super) origin: RepositoryOrigin,
    spelling:          Spelling,
}

impl Checkout {
    /// The root of the innermost repository that holds `directory`.
    pub(super) async fn innermost(directory: &Path) -> Result<Option<PathBuf>> {
        for candidate in directory.ancestors() {
            if async_fs_io::try_exists(candidate.join(".git")).await? {
                return Ok(Some(candidate.to_owned()));
            }
        }
        Ok(None)
    }

    pub(super) async fn read(root: PathBuf) -> Result<Self> {
        tokio::task::spawn_blocking(move || {
            if root.join(".git").symlink_metadata().is_err() {
                return Ok(Self {
                    origin: RepositoryOrigin::of_directory(&root)?,
                    spelling: Spelling::default(),
                    root,
                });
            }
            let repository =
                gix::open(&root).context("open local Git clone")?;
            Ok(Self {
                origin: RepositoryOrigin::of_checkout(&repository, &root)?,
                spelling: Spelling::of(&repository)?,
                root,
            })
        })
        .await?
    }

    /// Where the existing file `file` is, with every directory by its own
    /// path. Git holds a symbolic link as a file of its own, so a link to a
    /// file is not followed.
    pub(super) async fn place(file: &Path) -> Result<PathBuf> {
        if !async_fs_io::symlink_metadata(file).await?.is_symlink() {
            return Ok(async_fs_io::canonicalize(file).await?);
        }
        let name = file.file_name().context("a link has a name")?;
        let directory = match file.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        Ok(async_fs_io::canonicalize(directory).await?.join(name))
    }

    /// The path of the file at `place` from the root, as Git spells it.
    pub(super) fn path(&self, place: &Path) -> Result<String> {
        let path = portable(place.strip_prefix(&self.root)?)?;
        Ok(self.spelling.of_path(&path))
    }
}

/// `path` with its parts separated by `/`, as on every platform in Git.
pub(super) fn portable(path: &Path) -> Result<String> {
    let mut parts = Vec::new(); // bounded: the components of one path.
    for part in path.components() {
        let Component::Normal(part) = part else {
            bail!("a path in a repository has no traversal")
        };
        parts.push(part.to_str().context("a file path must be UTF-8")?);
    }
    Ok(parts.join("/"))
}
