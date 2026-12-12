//! The private staging directory one publication is written into before it
//! is promoted to its destination.
use {
    super::file_release::FileRelease,
    anyhow::Result,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
    uuid::Uuid,
};

pub(in crate::publication::renderers) struct Staging {
    pub path: PathBuf,
    cleanup:  Arc<Cleanup>,
}

struct Cleanup {
    path: PathBuf,
}

impl Staging {
    pub async fn new(destination: &Path) -> Result<Self> {
        let path = destination
            .with_file_name(format!(".grapharch-stage-{}", Uuid::new_v4()));
        async_fs_io::create_dir(&path).await?;
        Ok(Self {
            cleanup: Arc::new(Cleanup { path: path.clone() }),
            path,
        })
    }

    /// Run native work against this stage through the filesystem SDK.
    pub async fn with_native<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&async_fs_io::BlockingFs, &Path) -> Result<T>
        + Send
        + 'static,
    ) -> Result<T> {
        let cleanup = self.cleanup.clone();
        async_fs_io::with_blocking_fs(move |filesystem| {
            // Native work survives cancellation of its awaiter. Keep cleanup
            // ownership in the job until its last filesystem operation ends.
            let _cleanup = cleanup;
            operation(filesystem, &_cleanup.path)
        })
        .await
    }

    /// Remove whatever remains of the stage after `outcome`, then return
    /// `outcome`. A failed publication keeps its own error as the cause; a
    /// cleanup failure is attached to it instead of replacing it.
    pub async fn finish<T>(&self, outcome: Result<T>) -> Result<T> {
        match (outcome, self.cleanup().await) {
            (Ok(value), Ok(())) => Ok(value),
            (Ok(_), Err(cleanup)) => Err(cleanup),
            (Err(error), Ok(())) => Err(error),
            (Err(error), Err(cleanup)) => {
                Err(error.context(format!(
                    "publication failed, and then its stage could not be \
                     removed ({cleanup:#})"
                )))
            },
        }
    }

    async fn cleanup(&self) -> Result<()> {
        match FileRelease::platform().remove_dir_all(&self.path).await {
            Ok(()) => Ok(()),
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) =>
            {
                Ok(())
            },
            Err(error) => {
                Err(anyhow::Error::new(error).context(format!(
                    "cannot remove publication stage {}",
                    self.path.display()
                )))
            },
        }
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let path = self.path.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if let Err(error) = async_fs_io::remove_dir_all(&path).await &&
                    error.kind() != Some(std::io::ErrorKind::NotFound)
                {
                    tracing::error!(
                        "cannot remove abandoned staging directory {}: {error}",
                        path.display()
                    );
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_failed_cleanup_keeps_the_publication_error_as_the_cause()
    -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        // A file in place of the stage directory cannot be removed as one.
        let path = root.path().join("stage");
        let stage = Staging {
            cleanup: Arc::new(Cleanup { path: path.clone() }),
            path,
        };
        async_fs_io::write_bytes(&stage.path, b"not a directory").await?;
        let error = stage
            .finish::<()>(Err(anyhow::anyhow!("book worker failed")))
            .await
            .err()
            .ok_or_else(|| anyhow::anyhow!("publication succeeded"))?;
        assert_eq!(
            error.root_cause().to_string(),
            "book worker failed"
        );
        assert!(
            format!("{error:#}").contains("cannot remove publication stage"),
            "{error:#}"
        );
        root.remove().await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_promoted_stage_is_already_gone() -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let stage = Staging::new(&root.path().join("destination")).await?;
        async_fs_io::remove_dir_all(&stage.path).await?;
        stage.finish(Ok(())).await?;
        root.remove().await?;
        Ok(())
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;

    async fn wait_until_absent(path: &Path) -> Result<()> {
        while async_fs_io::try_exists(path).await? {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        Ok(())
    }

    #[tokio::test]
    async fn cancelled_awaiter_keeps_the_stage_until_native_work_finishes()
    -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let stage = Staging::new(&root.path().join("published")).await?;
        let path = stage.path.clone();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (finished_tx, finished_rx) = tokio::sync::oneshot::channel();
        let (continue_tx, continue_rx) = std::sync::mpsc::channel();
        let task = tokio::spawn(async move {
            stage
                .with_native(move |filesystem, path| {
                    started_tx.send(()).unwrap();
                    continue_rx.recv().unwrap();
                    let result = filesystem
                        .write_bytes(path.join("completed"), b"complete");
                    let _ = finished_tx.send(result.is_ok());
                    result.map_err(Into::into)
                })
                .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(3), started_rx)
            .await??;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let kept_during_work = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            wait_until_absent(&path),
        )
        .await
        .is_err();
        continue_tx.send(())?;
        let completed = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            finished_rx,
        )
        .await??;
        let removed_after_work = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            wait_until_absent(&path),
        )
        .await;
        root.remove().await?;
        assert!(
            kept_during_work,
            "stage was removed before native work finished"
        );
        assert!(
            completed,
            "native work lost its staging directory"
        );
        removed_after_work??;
        Ok(())
    }
}
