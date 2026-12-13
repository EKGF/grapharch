//! Cooperatively acquired cache lease retained by the complete native fetch.
use {
    anyhow::Result,
    async_fs_io::{BlockingFs, ExclusiveLock},
    std::path::{Path, PathBuf},
};

pub(super) struct CacheLease {
    path:  PathBuf,
    lease: ExclusiveLock,
}

impl CacheLease {
    pub(super) async fn acquire(root: &Path, url: &str) -> Result<Self> {
        async_fs_io::ensure_dir(root).await?;
        let key =
            crate::publication::core::dataset::identity("git-cache", &[url])
                .as_str()
                .rsplit(':')
                .next()
                .expect("Git cache identity")
                .to_owned();
        let lease = async_fs_io::acquire_exclusive_lock_wait(
            root.join(format!("{key}.lock")),
        )
        .await?;
        Ok(Self { path: root.join(key), lease })
    }

    pub(super) fn path(&self) -> &Path { &self.path }

    pub(super) fn finish<T>(
        self,
        filesystem: &BlockingFs,
        result: Result<T>,
    ) -> Result<T> {
        match (
            result,
            filesystem.release_exclusive_lock(self.lease),
        ) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(error), Ok(())) => Err(error),
            (Ok(_), Err(error)) => Err(error.into()),
            (Err(error), Err(unlock)) => {
                Err(error.context(format!(
                    "Git cache lease release also failed: {unlock}"
                )))
            },
        }
    }
}
