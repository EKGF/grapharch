//! Bounded reads and path resolution for actual Rust module inputs.
use {
    super::{CommitSha, syntax::Syntax},
    anyhow::{Context, Result, ensure},
    sha2::{Digest, Sha256},
    std::path::{Component, Path, PathBuf},
    tokio::{
        fs::{self, File},
        io::AsyncReadExt,
    },
};

const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;

pub(super) async fn candidate(
    root: &Path,
    path: PathBuf,
) -> Result<Option<PathBuf>> {
    let absolute = match fs::canonicalize(&path).await {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None)
        },
        Err(error) => {
            return Err(error)
                .with_context(|| format!("resolve {}", path.display()))
        },
    };
    ensure!(
        absolute.starts_with(root),
        "Rust source {} leaves the checkout",
        path.display()
    );
    ensure!(
        absolute == lexical(&path),
        "Rust source {} traverses a symlink",
        path.display()
    );
    ensure!(
        fs::metadata(&absolute).await?.is_file(),
        "Rust source {} is not a regular file",
        path.display()
    );
    Ok(Some(absolute))
}

async fn read(path: &Path) -> Result<String> {
    let file = File::open(path)
        .await
        .with_context(|| format!("open Rust source {}", path.display()))?;
    let mut bytes = Vec::new(); // bounded by MAX_SOURCE_BYTES.
    file.take((MAX_SOURCE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .await?;
    ensure!(
        bytes.len() <= MAX_SOURCE_BYTES,
        "Rust source {} exceeds {MAX_SOURCE_BYTES} bytes",
        path.display()
    );
    String::from_utf8(bytes)
        .with_context(|| format!("Rust source {} is not UTF-8", path.display()))
}

fn default_paths(directory: &Path, name: &str) -> [PathBuf; 2] {
    [
        directory.join(format!("{name}.rs")),
        directory.join(name).join("mod.rs"),
    ]
}

pub(super) struct ModulePaths {
    child:     PathBuf,
    attribute: PathBuf,
}

impl ModulePaths {
    pub(super) fn file(file: &Path, directory_relative: bool) -> Result<Self> {
        let parent = file.parent().context("Rust file needs a directory")?;
        let mut child = parent.to_owned();
        if !directory_relative &&
            file.file_name().is_some_and(|name| name != "mod.rs")
        {
            child.push(file.file_stem().context("Rust file needs a name")?);
        }
        Ok(Self { child, attribute: parent.to_owned() })
    }

    pub(super) fn inline(&self, name: &str, path: Option<&Path>) -> Self {
        let directory = path.map_or_else(
            || self.child.join(name),
            |path| self.attribute.join(path),
        );
        Self { child: directory.clone(), attribute: directory }
    }

    pub(super) async fn external(
        &self,
        root: &Path,
        name: &str,
        path: Option<&Path>,
    ) -> Result<Option<PathBuf>> {
        if let Some(path) = path {
            return candidate(root, self.attribute.join(path)).await;
        }
        let [flat, nested] = default_paths(&self.child, name);
        let flat = candidate(root, flat).await?;
        let nested = candidate(root, nested).await?;
        ensure!(
            flat.is_none() || nested.is_none(),
            "Rust module {name} has both a flat source file and a mod.rs in {}",
            self.child.display()
        );
        Ok(flat.or(nested))
    }
}

/// Normalize lexical path components without following a link.
fn lexical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => (),
            Component::ParentDir => {
                result.pop();
            },
            _ => result.push(component.as_os_str()),
        }
    }
    result
}

#[derive(Clone)]
pub(super) struct GitEvidence {
    repository: gix::ThreadSafeRepository,
    tree:       gix::ObjectId,
    commit:     CommitSha,
}

impl GitEvidence {
    pub(super) async fn open(
        root: &Path,
        commit: Option<CommitSha>,
    ) -> Result<Option<Self>> {
        let Some(commit) = commit else {
            return Ok(None)
        };
        let root = root.to_owned();
        tokio::task::spawn_blocking(move || {
            let repository = gix::open(root)?;
            let oid = gix::ObjectId::from_hex(commit.as_str().as_bytes())?;
            let tree = repository.find_commit(oid)?.tree_id()?.detach();
            Ok(Some(Self {
                repository: repository.into_sync(),
                tree,
                commit,
            }))
        })
        .await?
    }

    fn proves(&self, path: &str, bytes: &[u8]) -> Result<bool> {
        let repository = self.repository.to_thread_local();
        let tree = repository.find_tree(self.tree)?;
        let Some(entry) = tree.lookup_entry_by_path(path)? else {
            return Ok(false)
        };
        if !entry.mode().is_blob() {
            return Ok(false);
        }
        let observed = gix::objs::compute_hash(
            repository.object_hash(),
            gix::objs::Kind::Blob,
            bytes,
        )?;
        Ok(entry.object_id() == observed)
    }
}

pub(super) struct ObservedFile {
    pub(super) syntax: Syntax,
    pub(super) digest: String,
    pub(super) commit: Option<CommitSha>,
}

pub(super) async fn observe(
    path: &Path,
    relative: &str,
    git: Option<GitEvidence>,
) -> Result<ObservedFile> {
    let source = read(path).await?;
    let relative = relative.to_owned();
    tokio::task::spawn_blocking(move || {
        let digest = hex::encode(Sha256::digest(source.as_bytes()));
        let commit = match git {
            Some(git) if git.proves(&relative, source.as_bytes())? => {
                Some(git.commit)
            },
            _ => None,
        };
        let syntax = Syntax::parse(&source)
            .with_context(|| format!("parse Rust source {relative}"))?;
        Ok(ObservedFile { syntax, digest, commit })
    })
    .await?
}
