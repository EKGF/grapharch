//! The directory that builds are published in.
//!
//! It holds the last complete build, and in [`OWN`] what GraphArch needs to
//! replace that build: a lock, the build in progress, and the record of the
//! last complete one. A preview builds in a stage there and exchanges the
//! files only when the build is complete, so a build that fails or is
//! interrupted leaves the last good one as it was.
mod lease;
mod record;
mod stage;
#[cfg(test)]
mod tests;

pub(crate) use stage::Stage;
use {
    anyhow::{Context, Result, ensure},
    lease::Lease,
    record::Record,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
    tokio::sync::RwLock,
};

/// The files that belong to no build, in the output directory.
const OWN: &str = ".preview";
/// Keeps the output out of every source discovery, also when it lies among
/// the sources and has no hidden name.
const IGNORE: &str = ".grapharchignore";

/// Who chose the output directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// The user, with `--output`: it may hold files of others.
    Explicitly,
    /// GraphArch: everything in it is generated.
    ByDefault,
}

/// The output directory, which no other process writes to while this value
/// exists.
pub struct OutputDirectory {
    root:   PathBuf,
    lease:  Lease,
    /// Held for writing while the files are exchanged, and for reading while
    /// one of them is opened.
    access: Arc<RwLock<()>>,
}

impl OutputDirectory {
    /// Create `path` if needed and keep other processes from writing to it.
    /// What an interrupted run left behind is removed.
    pub async fn acquire(path: &Path, chosen: Chosen) -> Result<Self> {
        ensure!(
            chosen == Chosen::ByDefault || Self::may_replace(path).await?,
            "{} has files that `grapharch serve` did not write, and it \
             replaces everything in its output directory; choose a new or \
             empty directory with --output",
            path.display()
        );
        let own = path.join(OWN);
        async_fs_io::ensure_dir(&own)
            .await
            .with_context(|| Self::unwritable(path))?;
        let root = async_fs_io::canonicalize(path).await?;
        let own = root.join(OWN);
        let lease = Lease::acquire(&own, &root).await?;
        Stage::remove_abandoned(&own).await?;
        async_fs_io::write_bytes(
            root.join(IGNORE),
            b"# Written by GraphArch: generated files are never sources.\n*\n",
        )
        .await
        .with_context(|| Self::unwritable(path))?;
        Ok(Self { root, lease, access: Arc::default() })
    }

    /// What to do when nothing can be written to `path`.
    pub fn unwritable(path: &Path) -> String {
        format!(
            "cannot write to {}; choose another directory with --output",
            path.display()
        )
    }

    /// Whether `path` is new, empty, or the output of an earlier preview.
    async fn may_replace(path: &Path) -> Result<bool> {
        if Self::exists(path).await? {
            return Ok(true);
        }
        let Some(mut entries) =
            async_fs_io::DirectoryReader::open_if_exists(path).await?
        else {
            return Ok(true);
        };
        Ok(entries.next().await?.is_none())
    }

    /// Whether `path` is an output directory that [`Self::acquire`] made.
    pub async fn exists(path: &Path) -> Result<bool> {
        Ok(async_fs_io::try_exists(path.join(OWN)).await?)
    }

    /// The canonical path.
    pub fn path(&self) -> &Path { &self.root }

    /// Tell other processes that this one serves the output at `url`.
    pub(crate) async fn announce(&self, url: &str) -> Result<()> {
        self.lease.announce(url).await
    }

    /// The home directory of the last complete build, if there is one.
    pub(crate) async fn last_home(&self) -> Result<Option<PathBuf>> {
        let Some(record) = Record::read(&self.own()).await? else {
            return Ok(None);
        };
        let home = record.home_in(&self.root);
        Ok(async_fs_io::try_exists(home.join("index.html"))
            .await?
            .then_some(home))
    }

    /// Forget the last build before its files change. A build that writes
    /// here directly calls [`Self::complete`] at its end.
    pub async fn begin(&self) -> Result<()> {
        Record::remove(&self.own()).await
    }

    /// Record the complete build whose home directory is `home`.
    pub async fn complete(&self, home: &Path) -> Result<()> {
        Record::of(home, &self.root)?.write(&self.own()).await
    }

    /// A directory for a build that is not published yet.
    pub(crate) async fn stage(&self) -> Result<Stage> {
        Stage::create(&self.own()).await
    }

    /// Replace the published build with the one in `stage`, whose home
    /// directory is `home`. Returns the published home directory. When a
    /// file cannot be moved, the published build stays.
    pub(crate) async fn publish(
        &self,
        stage: Stage,
        home: &Path,
    ) -> Result<PathBuf> {
        let record = Record::of(home, stage.path())?;
        let published = record.home_in(&self.root);
        let exclusive = self.access.clone().write_owned().await;
        let (root, own, build) = (self.root.clone(), self.own(), stage.clone());
        let result = async_fs_io::with_blocking_fs(move |filesystem| {
            let _exclusive = exclusive;
            build.exchange(
                filesystem,
                &root,
                &[OWN, IGNORE],
                &Record::file(&own),
                record.text(),
            )
        })
        .await;
        stage.discard().await;
        result.map(|()| published)
    }

    /// Remove a build that was interrupted, once an exchange that already
    /// runs has ended.
    pub(crate) async fn discard_builds(&self) -> Result<()> {
        let _exclusive = self.access.write().await;
        Stage::remove_abandoned(&self.own()).await
    }

    /// Holds off an exchange of the files while one of them is opened.
    pub(crate) fn access(&self) -> Arc<RwLock<()>> { self.access.clone() }

    fn own(&self) -> PathBuf { self.root.join(OWN) }
}
