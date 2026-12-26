//! A build that is not published yet, and its exchange for the published one.
use {
    anyhow::{Context, Result},
    async_fs_io::{BlockingFs, DirectoryReader, FsError},
    std::{
        ffi::{OsStr, OsString},
        path::{Path, PathBuf},
        time::Duration,
    },
};

const STAGE: &str = "build-";
const RETIRED: &str = "retired-";

/// The directory of one build in progress.
#[derive(Clone)]
pub(crate) struct Stage {
    path:    PathBuf,
    /// Where the files go that it replaces.
    retired: PathBuf,
}

impl Stage {
    /// A new directory among the files in `own`.
    pub(super) async fn create(own: &Path) -> Result<Self> {
        let id = uuid::Uuid::new_v4();
        let path = own.join(format!("{STAGE}{id}"));
        async_fs_io::create_dir(&path)
            .await
            .context("create a directory for the build")?;
        Ok(Self { path, retired: own.join(format!("{RETIRED}{id}")) })
    }

    pub(crate) fn path(&self) -> &Path { &self.path }

    /// Remove the files that no build needs: those of a build that is not
    /// published, or those that a published one replaced.
    pub(crate) async fn discard(&self) {
        Self::remove(&self.retired).await;
        Self::remove(&self.path).await;
    }

    /// Remove what runs that ended early left among the files in `own`.
    pub(super) async fn remove_abandoned(own: &Path) -> Result<()> {
        let mut entries = DirectoryReader::open(own).await?;
        while let Some(entry) = entries.next().await? {
            let left = entry.name().to_str().is_some_and(|name| {
                name.starts_with(STAGE) || name.starts_with(RETIRED)
            });
            if left {
                Self::remove(entry.path()).await;
            }
        }
        Ok(())
    }

    /// Exchange the files of `root`, except those named in `kept`, for the
    /// files of this stage. `record`, a file outside both, tells of the build
    /// in `root`; it gets the text `home` once all files are in place. When a
    /// file cannot be moved, everything goes back.
    ///
    /// The exchange is one native job, so ending the preview does not
    /// interrupt it.
    pub(super) fn exchange(
        &self,
        filesystem: &BlockingFs,
        root: &Path,
        kept: &[&str],
        record: &Path,
        home: &str,
    ) -> Result<()> {
        let mut moved = Vec::new(); // bounded: the entries of two directories.
        let retired_record = record.with_extension("retired");
        let result = (|| {
            filesystem.create_dir(&self.retired)?;
            if filesystem.try_exists(record)? {
                Self::rename(filesystem, record, &retired_record)?;
                moved.push((record.to_owned(), retired_record.clone()));
            }
            for (from, to) in
                [(root, self.retired.as_path()), (&self.path, root)]
            {
                for name in Self::names(filesystem, from, kept)? {
                    let (from, to) = (from.join(&name), to.join(&name));
                    Self::rename(filesystem, &from, &to)?;
                    moved.push((from, to));
                }
            }
            filesystem.write_bytes(record, home.as_bytes())?;
            anyhow::Ok(())
        })();
        if let Err(error) = &result {
            for (from, to) in moved.iter().rev() {
                Self::rename(filesystem, to, from).with_context(|| {
                    format!(
                        "the new build could not be published ({error:#}), \
                         and the last one could not be put back"
                    )
                })?;
            }
        }
        result.context("replace the published build")
    }

    /// The names of the entries of `directory`, without those in `kept`.
    // bounded: the entries of one output directory: targets, not pages.
    fn names(
        filesystem: &BlockingFs,
        directory: &Path,
        kept: &[&str],
    ) -> Result<Vec<OsString>> {
        let mut names = Vec::new();
        for entry in filesystem.read_dir(directory)? {
            let entry = entry?;
            if !kept.iter().any(|kept| entry.name() == OsStr::new(kept)) {
                names.push(entry.name().to_owned());
            }
        }
        Ok(names)
    }

    /// Rename, and on Windows wait up to three seconds for a program that
    /// still reads a file.
    fn rename(
        filesystem: &BlockingFs,
        from: &Path,
        to: &Path,
    ) -> Result<(), FsError> {
        let mut delay = Duration::from_millis(25);
        loop {
            match filesystem.rename(from, to) {
                Err(error)
                    if Self::in_use(&error) &&
                        delay < Duration::from_secs(2) =>
                {
                    std::thread::sleep(delay);
                    delay *= 2;
                },
                outcome => return outcome,
            }
        }
    }

    /// `ERROR_ACCESS_DENIED` and `ERROR_SHARING_VIOLATION`.
    fn in_use(error: &FsError) -> bool {
        cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32))
    }

    /// Remove a directory that no build needs. The next run removes what
    /// cannot be removed now.
    async fn remove(path: &Path) {
        if let Err(error) = async_fs_io::remove_dir_all_if_exists(path).await {
            tracing::warn!("remove {}: {error}", path.display());
        }
    }
}
