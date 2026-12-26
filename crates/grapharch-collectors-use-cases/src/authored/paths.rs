use {
    anyhow::{Result, ensure},
    std::{
        collections::BTreeMap,
        path::{Component, Path, PathBuf},
    },
};

/// The entries of one use-case subtree.
#[derive(Default)]
pub(super) struct Discovered {
    /// The files of each use case, by its identity in the subtree. More than
    /// one is a mistake.
    // bounded: at most 256 authored use-case pages.
    pub(super) pages: BTreeMap<String, Vec<PathBuf>>,
    /// Entries that cannot be use cases, and why.
    // bounded: at most 1024 entries.
    pub(super) refused: Vec<(PathBuf, &'static str)>,
}

pub(super) async fn discover(root: &Path, source: &str) -> Result<Discovered> {
    ensure!(
        !source.is_empty() &&
            Path::new(source)
                .components()
                .all(|part| matches!(part, Component::Normal(_))),
        "use-case source must be project-relative without traversal"
    );
    let directory = async_fs_io::canonicalize(root.join(source)).await?;
    ensure!(
        directory.starts_with(root),
        "use-case source escapes project root"
    );
    let mut pending = vec![directory.clone()]; // bounded: at most 256 source directories.
    let mut found = Discovered::default();
    let mut pages = 0;
    let mut count = 0;
    while let Some(path) = pending.pop() {
        let mut entries = async_fs_io::DirectoryReader::open(path).await?;
        while let Some(entry) = entries.next().await? {
            count += 1;
            ensure!(
                count <= 1024,
                "authored use-case subtree exceeds 1024 entries"
            );
            let name = entry.name().to_owned();
            if name.to_string_lossy().starts_with(['.', '_']) {
                continue;
            }
            let kind = entry.kind();
            if matches!(kind, async_fs_io::DirectoryEntryKind::Symlink) {
                found.refused.push((
                    entry.path().to_owned(),
                    "use-case subtree cannot contain symbolic links",
                ));
                continue;
            }
            if matches!(kind, async_fs_io::DirectoryEntryKind::Directory) {
                ensure!(
                    pending.len() < 256,
                    "use-case directory budget exceeded"
                );
                pending.push(entry.path().to_owned());
            } else if entry
                .path()
                .to_owned()
                .extension()
                .is_some_and(|ext| ext == "md")
            {
                let path = entry.path().to_owned();
                let Some(relative) = path.strip_prefix(&directory)?.to_str()
                else {
                    found.refused.push((path, "use-case path must be UTF-8"));
                    continue;
                };
                let relative = relative.replace('\\', "/");
                if relative == "index.md" {
                    continue;
                }
                let id = relative
                    .strip_suffix("/index.md")
                    .or_else(|| relative.strip_suffix(".md"))
                    .unwrap()
                    .to_owned();
                ensure!(pages < 256, "use-case source exceeds 256 pages");
                pages += 1;
                found.pages.entry(id).or_default().push(path);
            }
        }
    }
    for files in found.pages.values_mut() {
        files.sort();
    }
    found.refused.sort();
    Ok(found)
}
pub(super) fn resolve(id: &str, reference: &str) -> Result<String> {
    ensure!(
        !reference.is_empty() &&
            reference.len() <= 2048 &&
            !reference.contains('\\'),
        "invalid authored use-case reference"
    );
    let mut parts: Vec<&str> = if reference.starts_with('/') {
        Vec::new()
    } else {
        id.split('/').collect()
    }; // bounded: source/reference paths at most 2048 bytes.
    for part in reference.trim_start_matches('/').split('/') {
        match part {
            ".." => {
                ensure!(
                    parts.pop().is_some(),
                    "use-case reference escapes subtree"
                );
            },
            "." => {},
            "" => anyhow::bail!("empty use-case reference segment"),
            part => {
                ensure!(
                    part.chars().all(|ch| {
                        ch.is_ascii_alphanumeric() ||
                            matches!(ch, '-' | '_' | '.')
                    }),
                    "invalid use-case path segment"
                );
                parts.push(part);
            },
        }
    }
    ensure!(
        !parts.is_empty(),
        "use-case reference selects the collection overview, not a UseCase; \
         independent roots require explicit is-part-of: []"
    );
    Ok(parts.join("/"))
}
