//! What an output directory says about the complete build in it.
use {
    anyhow::{Context, Result},
    std::path::{Component, Path, PathBuf},
};

const FILE: &str = "home";
/// Longer than any path that a build publishes.
const BYTES: usize = 64 * 1024;

/// The home directory of a complete build, relative to its output directory
/// and with `/` separators.
pub(super) struct Record(String);

impl Record {
    /// The record of a build in `root` with the home directory `home`.
    pub(super) fn of(home: &Path, root: &Path) -> Result<Self> {
        let home = home.strip_prefix(root).with_context(|| {
            format!(
                "the home page in {} lies in the output directory {}",
                home.display(),
                root.display()
            )
        })?;
        let parts: Option<Vec<&str>> =
            home.iter().map(|part| part.to_str()).collect(); // bounded: a path.
        let parts =
            parts.context("the name of a published directory is not UTF-8")?;
        Ok(Self(parts.join("/")))
    }

    /// Where the record is among the files in `own`.
    pub(super) fn file(own: &Path) -> PathBuf { own.join(FILE) }

    pub(super) fn text(&self) -> &str { &self.0 }

    /// The record among the files in `own`. One that names no directory of
    /// the output counts as none.
    pub(super) async fn read(own: &Path) -> Result<Option<Self>> {
        let home =
            async_fs_io::read_string_bounded_if_exists(Self::file(own), BYTES)
                .await?;
        Ok(home
            .filter(|home| {
                Path::new(home)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
            })
            .map(Self))
    }

    pub(super) async fn write(&self, own: &Path) -> Result<()> {
        Ok(
            async_fs_io::atomic_write_string(Self::file(own), self.text())
                .await?,
        )
    }

    pub(super) async fn remove(own: &Path) -> Result<()> {
        Ok(async_fs_io::remove_if_exists(Self::file(own)).await?)
    }

    pub(super) fn home_in(&self, root: &Path) -> PathBuf {
        let mut home = root.to_owned();
        home.extend(self.0.split('/').filter(|part| !part.is_empty()));
        home
    }
}
