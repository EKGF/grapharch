//! Contained targets publish inside their container's destination
//! (`ga:containsTarget`). Promoting the container carries their outputs into
//! its new generation instead of replacing them, and a container directory
//! created only to hold contained targets may be replaced by the container.
use {
    anyhow::{Result, ensure},
    std::path::{Path, PathBuf},
};

/// Contained destinations, relative to the container's destination.
pub struct Nested<'a> {
    paths: &'a [String],
}

impl<'a> Nested<'a> {
    pub fn new(paths: &'a [String]) -> Self { Self { paths } }

    /// Whether the container has no generation yet and `destination` holds
    /// only contained outputs published before it.
    pub fn shell(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        destination: &Path,
    ) -> Result<bool> {
        if self.paths.is_empty() ||
            !filesystem.try_exists(destination)? ||
            filesystem.try_exists(destination.join("manifest.yaml"))?
        {
            return Ok(false);
        }
        for entry in filesystem.read_dir(destination)? {
            let name = entry?.name().to_owned();
            let name = name.to_string_lossy();
            ensure!(
                self.paths.iter().any(|path| {
                    let first = path.split('/').next().unwrap_or_default();
                    name == first ||
                        name == format!(".grapharch-{first}.lock") ||
                        name == format!(".grapharch-{first}.request.yaml")
                }),
                "refusing to replace an unowned output directory: {} contains \
                 {name}, which no contained target owns",
                destination.display()
            );
        }
        Ok(true)
    }

    /// Check that the container rendered no file at a destination in `to`
    /// that a contained output in `from` moves to.
    pub fn check(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        from: &Path,
        to: &Path,
    ) -> Result<()> {
        for path in self.paths {
            for (source, target) in Self::entries(from, to, path) {
                ensure!(
                    !filesystem.try_exists(&source)? ||
                        !filesystem.try_exists(&target)?,
                    "the container output collides with contained target \
                     destination {path} at {}",
                    target.display()
                );
            }
        }
        Ok(())
    }

    /// Move every contained output, with its publication lock records, from
    /// the `from` generation into `to`. What is already in `to`
    /// stays: an interrupted build moved it, or a later one published it.
    pub fn carry(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        from: &Path,
        to: &Path,
    ) -> Result<()> {
        for path in self.paths {
            for (source, target) in Self::entries(from, to, path) {
                if !filesystem.try_exists(&source)? ||
                    filesystem.try_exists(&target)?
                {
                    continue;
                }
                if let Some(parent) = target.parent() {
                    filesystem.ensure_dir(parent)?;
                }
                filesystem.rename(source, target)?;
            }
        }
        Ok(())
    }

    fn entries(from: &Path, to: &Path, path: &str) -> Vec<(PathBuf, PathBuf)> {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        // bounded: one output plus its two publication records.
        let mut entries = vec![(from.join(path), to.join(path))];
        for record in [
            format!(".grapharch-{name}.lock"),
            format!(".grapharch-{name}.request.yaml"),
        ] {
            entries.push((
                from.join(parent).join(&record),
                to.join(parent).join(record),
            ));
        }
        entries
    }
}
