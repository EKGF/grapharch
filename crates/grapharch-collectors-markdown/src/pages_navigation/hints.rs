//! Bounded reading of .pages.yaml and its directory membership.
use {
    anyhow::{Context, Result, ensure},
    grapharch_core::{
        page::PageFormat,
        source_discovery::exclusions::{EntryKind, SourceExclusions},
    },
    serde::Deserialize,
    sha2::{Digest, Sha256},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Component, Path, PathBuf},
    },
};
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hints {
    title:    Option<String>,
    #[serde(default)]
    hide:     bool,
    nav:      Option<Vec<Item>>,
    #[serde(default)]
    collapse: bool,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Item {
    Path(String),
    Label(BTreeMap<String, String>),
}
pub(super) struct Entry {
    pub path:     PathBuf,
    pub label:    Option<String>,
    pub reserved: bool,
}
pub(super) struct Directory {
    pub source:   String,
    pub body:     String,
    pub revision: String,
    pub title:    Option<String>,
    pub hidden:   bool,
    pub items:    Vec<Entry>,
}
impl Directory {
    pub async fn read(
        root: &Path,
        directory: &Path,
        exclusions: &SourceExclusions,
    ) -> Result<Self> {
        let mut selected = None;
        for name in [".pages", ".pages.yaml"] {
            let path = directory.join(name);
            match async_fs_io::symlink_metadata(&path).await {
                Ok(metadata) => {
                    ensure!(
                        metadata.is_file(),
                        "navigation hints must be a regular file"
                    );
                    ensure!(
                        selected.is_none(),
                        "both .pages and .pages.yaml exist; keep one \
                         navigation hint file per directory"
                    );
                    selected = Some(path);
                },
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) => {},
                Err(error) => return Err(error.into()),
            }
        }
        let file = selected.unwrap_or_else(|| directory.join(".pages"));
        let mut source = grapharch_core::page::source_path(root, &file)?;
        let (mut body, hints, explicit) =
            match async_fs_io::symlink_metadata(&file).await {
                Ok(metadata) => {
                    ensure!(
                        metadata.is_file(),
                        "navigation hints must be a regular file"
                    );
                    let input =
                        grapharch_collector_support::source::FileInput::new(
                            "urn:grapharch:navigation-read",
                            "urn:grapharch:navigation-read",
                            file,
                        )?;
                    let (body, _) = input.authored().await?;
                    let hints =
                        super::super::mkdocs::validate_yaml_syntax(&body)
                            .and_then(|()| {
                                Ok(grapharch_core::yaml::from_str::<Hints>(
                                    &body,
                                )?)
                            })
                            .with_context(|| {
                                format!("navigation hints {source}")
                            })?;
                    ensure!(
                        !hints.collapse,
                        "collapse: true is not supported; express the desired \
                         navigation explicitly"
                    );
                    (body, hints, true)
                },
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) =>
                {
                    (String::new(), Hints::default(), false)
                },
                Err(error) => return Err(error.into()),
            };
        let mut available = BTreeSet::new(); // bounded: 512 entries per directory.
        let mut entries = async_fs_io::DirectoryReader::open(directory).await?;
        let mut visited = 0;
        while let Some(entry) = entries.next().await? {
            visited += 1;
            ensure!(
                visited <= 4096,
                "navigation discovery exceeds 4096 directory entries"
            );
            let name = entry
                .name()
                .to_owned()
                .to_str()
                .ok_or_else(|| {
                    anyhow::anyhow!("navigation names must be UTF-8")
                })?
                .to_owned();
            if name.starts_with(['.', '_']) {
                continue;
            }
            let kind = entry.kind();
            if exclusions.excludes(
                entry.path(),
                EntryKind::of(matches!(
                    kind,
                    async_fs_io::DirectoryEntryKind::Directory
                )),
            ) {
                continue;
            }
            if matches!(kind, async_fs_io::DirectoryEntryKind::Directory) &&
                !super::discovery::has_markdown(entry.path(), exclusions)
                    .await?
            {
                continue;
            }
            if matches!(kind, async_fs_io::DirectoryEntryKind::Directory) ||
                PageFormat::of(entry.path()).is_some()
            {
                ensure!(
                    !matches!(kind, async_fs_io::DirectoryEntryKind::Symlink),
                    "navigation rejects symlinks"
                );
                ensure!(
                    available.len() < 512,
                    "navigation directory exceeds 512 items"
                );
                available.insert(name);
            }
        }
        // The Markdown page of the same name has the address.
        let claimed: BTreeSet<String> = available
            .iter()
            .filter(|name| {
                name.strip_suffix(".mdx").is_some_and(|stem| {
                    available.contains(&format!("{stem}.md"))
                })
            })
            .cloned()
            .collect(); // bounded: 512 directory entries.
        available.retain(|name| !claimed.contains(name));
        if !explicit {
            source = format!(
                "{}/",
                grapharch_core::page::source_path(root, directory)?
            );
            body = available.iter().map(|name| format!("{name}\n")).collect(); // bounded: 512 directory entries.
        }
        let mut digest = Sha256::new();
        digest.update(body.as_bytes());
        for name in &available {
            digest.update(name.as_bytes());
            digest.update([0]);
        }
        let nav = hints.nav.unwrap_or_else(|| {
            let mut names: Vec<_> = available.iter().cloned().collect(); // bounded: at most512directory entries.
            names.sort_by_key(|name| {
                (
                    name != "index.md" && name != "index.mdx",
                    PageFormat::stem(name).is_none(),
                    name.clone(),
                )
            });
            names.into_iter().map(Item::Path).collect()
        });
        ensure!(
            nav.len() <= 512,
            "navigation exceeds 512 authored items"
        );
        let mut authored = Vec::new(); // bounded: 512 authored items.
        let mut explicit_paths = BTreeSet::new(); // bounded: 512 authored items.
        for item in nav {
            let (path, label) = match item {
                Item::Path(path) => (path, None),
                Item::Label(labels) => {
                    ensure!(
                        labels.len() == 1,
                        "navigation label must map to exactly one path"
                    );
                    let (label, path) = labels.into_iter().next().unwrap();
                    (path, Some(label))
                },
            };
            ensure!(
                explicit_paths.insert(path.clone()),
                "duplicate directory navigation entry {path}"
            );
            authored.push((path, label));
        }
        let mut items = Vec::new(); // bounded: 512 paths.
        for (path, label) in authored {
            if claimed.contains(&path) {
                continue;
            }
            if path == "..." {
                for name in &available {
                    if !explicit_paths.contains(name) {
                        items.push(Entry {
                            path:     directory.join(name),
                            label:    None,
                            reserved: false,
                        });
                    }
                }
                continue;
            }
            ensure!(
                !path.is_empty() &&
                    Path::new(&path)
                        .components()
                        .all(|part| matches!(part, Component::Normal(_))),
                "navigation path must be relative without traversal"
            );
            let kind = match async_fs_io::symlink_metadata(
                directory.join(&path),
            )
            .await
            {
                Ok(metadata) => EntryKind::of(metadata.is_dir()),
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) =>
                {
                    EntryKind::File
                },
                Err(error) => return Err(error.into()),
            };
            if exclusions.excludes(&directory.join(&path), kind) {
                if kind == EntryKind::File && PageFormat::stem(&path).is_some()
                {
                    items.push(Entry {
                        path:     directory.join(path),
                        label:    None,
                        reserved: true,
                    });
                }
                continue;
            }
            ensure!(
                async_fs_io::try_exists(directory.join(&path)).await?,
                "navigation source does not exist: {path}"
            );
            let path = directory.join(path);
            if async_fs_io::symlink_metadata(&path).await?.is_dir() &&
                !super::discovery::has_markdown(&path, exclusions).await?
            {
                continue;
            }
            items.push(Entry { path, label, reserved: false });
        }
        ensure!(
            items.len() <= 512,
            "navigation expansion exceeds 512 items"
        );
        Ok(Self {
            source,
            body,
            revision: hex::encode(digest.finalize()),
            title: hints.title,
            hidden: hints.hide,
            items,
        })
    }
}
