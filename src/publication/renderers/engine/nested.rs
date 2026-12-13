//! Contained targets publish inside their container's destination
//! (`ga:containsTarget`). Promoting the container carries their outputs into
//! its new generation instead of replacing them, and a container directory
//! created only to hold contained targets may be replaced by the container.
use {
    anyhow::{Result, ensure},
    std::path::{Path, PathBuf},
};

/// Contained destinations, relative to the container's destination.
pub(in crate::publication::renderers) struct Nested<'a> {
    paths: &'a [String],
}

impl<'a> Nested<'a> {
    pub(in crate::publication::renderers) fn new(paths: &'a [String]) -> Self {
        Self { paths }
    }

    pub(in crate::publication::renderers) fn paths(&self) -> &'a [String] {
        self.paths
    }

    /// Whether the container has no generation yet and `destination` holds
    /// only contained outputs published before it.
    pub(in crate::publication::renderers) fn shell(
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

    /// Move every contained output, with its publication lock records, from
    /// the `from` generation into `to`. A file the container rendered at a
    /// contained destination is a collision.
    pub(in crate::publication::renderers) fn carry(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        from: &Path,
        to: &Path,
    ) -> Result<()> {
        for path in self.paths {
            for (source, target) in Self::entries(from, to, path) {
                if !filesystem.try_exists(&source)? {
                    continue;
                }
                ensure!(
                    !filesystem.try_exists(&target)?,
                    "the container output collides with contained target \
                     destination {path} at {}",
                    target.display()
                );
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
