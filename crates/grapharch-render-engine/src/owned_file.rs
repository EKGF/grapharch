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
pub const COORDINATION: &str = ".grapharch";

/// Ownership record of one published file, keyed by its output-root path.
pub struct OwnedFile {
    pub directory: PathBuf,
    lock:          PathBuf,
    name:          String,
}

/// An exclusive lease on one owned file's record; released on drop.
pub struct Lease(async_fs_io::ExclusiveLock);

impl Lease {
    pub fn release(self, filesystem: &async_fs_io::BlockingFs) -> Result<()> {
        filesystem.release_exclusive_lock(self.0)?;
        Ok(())
    }
}

impl OwnedFile {
    /// The record key of a published path relative to the output root.
    pub fn key(relative: &Path) -> String {
        hex::encode(Sha256::digest(
            relative.to_string_lossy().replace('\\', "/").as_bytes(),
        ))
    }

    pub fn new(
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

    /// The other files that `target` published in this file's `destination`,
    /// such as an earlier edition of its PDF.
    pub fn others(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        coordination: &Path,
        destination: &Path,
        root: &Path,
        project: &str,
        target: &str,
    ) -> Result<Vec<Self>> {
        // bounded: the single files that the output's targets publish.
        let mut others = Vec::new();
        for entry in filesystem.read_dir(coordination.join("files"))? {
            let record = entry?.path().to_owned();
            let bytes = match filesystem.read_bounded(
                record.join("manifest.yaml"),
                super::files::METADATA_LIMIT as usize,
            ) {
                Ok(bytes) => bytes,
                // A lock file, or a record that is just being replaced.
                Err(error)
                    if matches!(
                        error.kind(),
                        Some(
                            std::io::ErrorKind::NotFound |
                                std::io::ErrorKind::NotADirectory
                        )
                    ) =>
                {
                    continue
                },
                Err(error) => return Err(error.into()),
            };
            let owner: PublicationManifest =
                grapharch_yaml::from_slice(&bytes)?;
            if owner.project != project || owner.target != target {
                continue
            }
            for name in owner.files.iter().filter(|name| **name != self.name) {
                let other = Self::new(
                    filesystem,
                    coordination,
                    destination,
                    name,
                    root,
                )?;
                // The key tells a file of the same name elsewhere apart.
                if other.directory.file_name() == record.file_name() {
                    others.push(other);
                }
            }
        }
        Ok(others)
    }

    /// Take the record's exclusive lease without waiting.
    pub fn lease(&self, filesystem: &async_fs_io::BlockingFs) -> Result<Lease> {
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
    pub fn check_owner(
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
        let owner: PublicationManifest = grapharch_yaml::from_slice(&bytes)?;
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
    pub fn replace(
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
    pub fn withdraw(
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
