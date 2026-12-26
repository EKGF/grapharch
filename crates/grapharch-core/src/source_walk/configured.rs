//! Whether a repository has a GraphArch directory of its own.
use {super::walker::GRAPHARCH_IGNORE, anyhow::Result, std::path::Path};

/// The directory for GraphArch's configuration and default output.
pub const GRAPHARCH_DIRECTORY: &str = ".grapharch";

/// Whether `root` or a directory beneath it, except those that the ignore
/// files leave out, has a [`GRAPHARCH_DIRECTORY`].
pub async fn has_grapharch_directory(root: &Path) -> Result<bool> {
    let root = root.to_owned();
    Ok(tokio::task::spawn_blocking(move || {
        ignore::WalkBuilder::new(root)
            .hidden(false)
            .parents(false)
            .require_git(false)
            .follow_links(false)
            .add_custom_ignore_filename(GRAPHARCH_IGNORE)
            .filter_entry(|entry| entry.file_name() != ".git")
            .build()
            .filter_map(Result::ok)
            .any(|entry| {
                entry.file_name() == GRAPHARCH_DIRECTORY &&
                    entry.file_type().is_some_and(|kind| kind.is_dir())
            })
    })
    .await?)
}
