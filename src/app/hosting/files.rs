use {
    anyhow::{Result, ensure},
    grapharch_core::environment_file::EnvironmentFile,
    grapharch_render_engine::files::is_coordination,
    std::{collections::BTreeSet, path::Path},
};

pub(super) struct Inventory {
    pub paths: BTreeSet<String>,
    bytes:     u64,
    entries:   usize,
}
impl Inventory {
    pub fn new() -> Self {
        Self { paths: BTreeSet::new(), bytes: 0, entries: 0 }
    }

    pub async fn copy(
        &mut self,
        source: &Path,
        root: &Path,
        prefix: &str,
    ) -> Result<()> {
        ensure!(
            async_fs_io::metadata(source).await?.is_dir(),
            "artifact input must be a directory"
        );
        // bounded: traversal has an 8192-entry ceiling across all source trees.
        let mut pending = vec![(source.to_path_buf(), prefix.to_owned())];
        while let Some((directory, target)) = pending.pop() {
            let mut children =
                async_fs_io::DirectoryReader::open(&directory).await?;
            while let Some(child) = children.next().await? {
                self.entries += 1;
                ensure!(
                    self.entries <= 8192,
                    "hosting artifact exceeds entry budget"
                );
                let name =
                    child.name().to_owned().into_string().map_err(|_| {
                        anyhow::anyhow!("artifact paths must be UTF-8")
                    })?;
                ensure!(
                    name != ".git" &&
                        !EnvironmentFile::is(Path::new(&name)) &&
                        name != ".vercel",
                    "private source file is not a publication artifact: {name}"
                );
                if is_coordination(&name) {
                    continue;
                }
                super::relative(&name)?;
                let path = if target.is_empty() {
                    name
                } else {
                    format!("{target}/{name}")
                };
                let kind = child.kind();
                ensure!(
                    !matches!(kind, async_fs_io::DirectoryEntryKind::Symlink),
                    "artifact symlinks are not supported"
                );
                if matches!(kind, async_fs_io::DirectoryEntryKind::Directory) {
                    pending.push((child.path().to_owned(), path));
                    continue;
                }
                ensure!(
                    matches!(kind, async_fs_io::DirectoryEntryKind::File),
                    "artifact must be a regular file"
                );
                ensure!(
                    self.paths.len() < 4096 && self.paths.insert(path.clone()),
                    "artifact file budget or path collision: {path}"
                );
                self.bytes = self
                    .bytes
                    .checked_add(
                        async_fs_io::metadata(child.path()).await?.len(),
                    )
                    .ok_or_else(|| {
                        anyhow::anyhow!("artifact byte count overflow")
                    })?;
                ensure!(
                    self.bytes <= 512 * 1024 * 1024,
                    "hosting artifact exceeds 512 MiB"
                );
                let destination = root.join(&path);
                async_fs_io::ensure_dir(
                    destination.parent().expect("destination has parent"),
                )
                .await?;
                async_fs_io::copy(child.path().to_owned(), destination).await?;
            }
        }
        Ok(())
    }
}
