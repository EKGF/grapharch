//! One complete build of the website, in the output directory.
use {
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
    tokio::sync::{RwLock, RwLockReadGuard},
};

/// A complete site.
pub(crate) struct Generation {
    number: u64,
    site:   PathBuf,
    access: Arc<RwLock<()>>,
}

impl Generation {
    /// Generation `number`, whose files in `site` change only while `access`
    /// is held for writing.
    pub(crate) fn new(
        number: u64,
        site: PathBuf,
        access: Arc<RwLock<()>>,
    ) -> Self {
        Self { number, site, access }
    }

    pub(crate) fn number(&self) -> u64 { self.number }

    pub(crate) fn site(&self) -> &Path { &self.site }

    /// Keeps the files in place until a file is opened.
    pub(crate) async fn opening(&self) -> RwLockReadGuard<'_, ()> {
        self.access.read().await
    }
}
