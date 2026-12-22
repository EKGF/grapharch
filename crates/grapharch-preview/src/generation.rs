//! One complete build of the website, in a temporary directory of its own.
use {
    anyhow::{Context, Result},
    std::path::{Path, PathBuf},
    tempfile::TempDir,
};

/// A complete site. Its directory is removed when the last request that
/// reads it ends, so a page never mixes two builds.
pub(crate) struct Generation {
    number: u64,
    _root:  TempDir,
    site:   PathBuf,
}

impl Generation {
    /// The directory a build writes generation `number` into.
    pub(crate) fn directory() -> Result<TempDir> {
        tempfile::Builder::new()
            .prefix("grapharch-serve-")
            .tempdir()
            .context("create a temporary directory for the preview")
    }

    pub(crate) fn new(number: u64, root: TempDir, site: PathBuf) -> Self {
        Self { number, _root: root, site }
    }

    pub(crate) fn number(&self) -> u64 { self.number }

    pub(crate) fn site(&self) -> &Path { &self.site }
}
