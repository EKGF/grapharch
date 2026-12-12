//! Asset directories do not create empty documentation navigation sections.
use {
    crate::publication::core::source_discovery::exclusions::{
        EntryKind,
        SourceExclusions,
    },
    anyhow::{Result, ensure},
    std::path::Path,
};
pub(super) async fn has_markdown(
    directory: &Path,
    exclusions: &SourceExclusions,
) -> Result<bool> {
    let mut pending = vec![directory.to_owned()]; // bounded: 512 discovered directories.
    let mut visited = 0;
    let mut directories = 1;
    while let Some(directory) = pending.pop() {
        let mut entries = async_fs_io::DirectoryReader::open(directory).await?;
        while let Some(entry) = entries.next().await? {
            visited += 1;
            ensure!(
                visited <= 4096,
                "navigation subtree discovery exceeds 4096 entries"
            );
            let kind = entry.kind();
            if exclusions.excludes(
                entry.path(),
                EntryKind::of(matches!(
                    kind,
                    async_fs_io::DirectoryEntryKind::Directory
                )),
            ) || entry
                .name()
                .to_owned()
                .to_string_lossy()
                .starts_with(['.', '_'])
            {
                continue;
            }
            ensure!(
                !matches!(kind, async_fs_io::DirectoryEntryKind::Symlink),
                "navigation rejects symlinks"
            );
            if matches!(kind, async_fs_io::DirectoryEntryKind::File) &&
                entry
                    .path()
                    .to_owned()
                    .extension()
                    .is_some_and(|ext| ext == "md")
            {
                return Ok(true);
            }
            if matches!(kind, async_fs_io::DirectoryEntryKind::Directory) {
                directories += 1;
                ensure!(
                    directories <= 512,
                    "navigation subtree exceeds 512 directories"
                );
                pending.push(entry.path().to_owned());
            }
        }
    }
    Ok(false)
}
