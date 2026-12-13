//! Ownership of single published files inside a destination directory that
//! several file-owning targets (PDF editions, RDF files) may share. Each file
//! has a record, keyed by its output-root path in the coordination area,
//! holding the owning target's manifest and any retained compiler input.
use {
    super::model::PublicationManifest,
    anyhow::{Context, Result, ensure},
    sha2::{Digest, Sha256},
    std::path::{Path, PathBuf},
    uuid::Uuid,
};

/// Output-root directory for per-file publication records and staging.
pub(in crate::publication::renderers) const COORDINATION: &str = ".grapharch";

/// Ownership record of one published file, keyed by its output-root path.
pub(in crate::publication::renderers) struct OwnedFile {
    pub directory: PathBuf,
    lock:          PathBuf,
    name:          String,
}

/// An exclusive lease on one owned file's record; released on drop.
pub(in crate::publication::renderers) struct Lease(async_fs_io::ExclusiveLock);

impl Lease {
    pub(in crate::publication::renderers) fn release(
        self,
        filesystem: &async_fs_io::BlockingFs,
    ) -> Result<()> {
        filesystem.release_exclusive_lock(self.0)?;
        Ok(())
    }
}

impl OwnedFile {
    /// The record key of a published path relative to the output root.
    pub(in crate::publication::renderers) fn key(relative: &Path) -> String {
        hex::encode(Sha256::digest(
            relative.to_string_lossy().replace('\\', "/").as_bytes(),
        ))
    }

    pub(in crate::publication::renderers) fn new(
        filesystem: &async_fs_io::BlockingFs,
        coordination: &Path,
        destination: &Path,
        name: &str,
        root: &Path,
    ) -> Result<Self> {
        let root = filesystem.canonicalize(root)?;
        let relative = destination
            .strip_prefix(&root)
            .context("published file destination lies outside the output root")?
            .join(name);
        let key = Self::key(&relative);
        let files = coordination.join("files");
        filesystem.ensure_dir(&files)?;
        Ok(Self {
            directory: files.join(&key),
            lock:      files.join(format!("{key}.lock")),
            name:      name.to_owned(),
        })
    }

    /// Take the record's exclusive lease without waiting.
    pub(in crate::publication::renderers) fn lease(
        &self,
        filesystem: &async_fs_io::BlockingFs,
    ) -> Result<Lease> {
        let lock = filesystem.acquire_exclusive_lock(&self.lock).with_context(
            || {
                format!(
                    "publication lease is unavailable: {}",
                    self.lock.display()
                )
            },
        )?;
        Ok(Lease(lock))
    }

    /// Fail fast unless the published path is absent or owned by `target`.
    pub(in crate::publication::renderers) fn check_owner(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        _lease: &Lease,
        destination: &Path,
        project: &str,
        target: &str,
    ) -> Result<()> {
        let published = destination.join(&self.name);
        match filesystem.symlink_metadata(&published) {
            Ok(_) => {},
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) =>
            {
                return Ok(())
            },
            Err(error) => return Err(error.into()),
        }
        let bytes = filesystem
            .read_bounded(
                self.directory.join("manifest.yaml"),
                super::files::METADATA_LIMIT as usize,
            )
            .with_context(|| {
                format!(
                    "refusing to replace an unowned file: {}",
                    published.display()
                )
            })?;
        let owner: PublicationManifest = serde_yaml::from_slice(&bytes)?;
        ensure!(
            owner.project == project && owner.target == target,
            "file name collision: {} is already published by target {}",
            published.display(),
            owner.target
        );
        ensure!(
            filesystem.symlink_metadata(&published)?.is_file(),
            "a published file must be a regular file"
        );
        Ok(())
    }

    /// Replace the published file and its record. `record` holds the
    /// owner's `manifest.yaml` and the `retained` files kept beside it.
    pub(in crate::publication::renderers) fn replace(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        _lease: &Lease,
        file: &Path,
        record: &Path,
        destination: &Path,
        retained: &[String],
    ) -> Result<()> {
        let next = self
            .directory
            .with_extension(format!("next-{}", Uuid::new_v4()));
        filesystem.create_dir(&next)?;
        for name in retained {
            let target = next.join(name);
            filesystem
                .ensure_dir(target.parent().expect("record file parent"))?;
            filesystem.rename(record.join(name), target)?;
        }
        filesystem.rename(
            record.join("manifest.yaml"),
            next.join("manifest.yaml"),
        )?;
        filesystem.ensure_dir(destination)?;
        filesystem.rename(file, destination.join(&self.name))?;
        if filesystem.try_exists(&self.directory)? {
            filesystem.remove_dir_all(&self.directory)?;
        }
        filesystem.rename(next, &self.directory)?;
        Ok(())
    }

    /// Withdraw a file its owner no longer publishes.
    pub(in crate::publication::renderers) fn withdraw(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        _lease: &Lease,
        destination: &Path,
    ) -> Result<()> {
        let published = destination.join(&self.name);
        match filesystem.symlink_metadata(&published) {
            Ok(_) => filesystem.remove_file(published)?,
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) => {},
            Err(error) => return Err(error.into()),
        }
        if filesystem.try_exists(&self.directory)? {
            filesystem.remove_dir_all(&self.directory)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn metadata_errors_do_not_mean_a_published_file_is_absent()
    -> Result<()> {
        let directory =
            async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let root = async_fs_io::canonicalize(directory.path()).await?;
        let destination = root.join("published");
        async_fs_io::ensure_dir(&destination).await?;
        let outcomes = async_fs_io::with_blocking_fs(move |filesystem| {
            // bounded: deliberately invalid single filename component.
            let name = "x".repeat(300);
            let record = OwnedFile::new(
                filesystem,
                &root.join(COORDINATION),
                &destination,
                &name,
                &root,
            )?;
            let lease = record.lease(filesystem)?;
            Ok::<_, anyhow::Error>((
                record
                    .check_owner(
                        filesystem,
                        &lease,
                        &destination,
                        "urn:project",
                        "urn:target",
                    )
                    .is_err(),
                record.withdraw(filesystem, &lease, &destination).is_err(),
            ))
        })
        .await?;
        directory.remove().await?;
        assert_eq!(
            outcomes,
            (true, true),
            "metadata errors were treated as absent publication paths"
        );
        Ok(())
    }
}
