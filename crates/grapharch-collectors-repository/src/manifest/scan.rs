//! Find the manifests at a repository root and the workspace members they
//! name.
use {
    super::{
        cargo::CargoManifest,
        cargo_lock::CargoLock,
        go_mod,
        package_json::PackageJson,
        pyproject,
    },
    anyhow::{Context, Result, ensure},
    globset::{GlobBuilder, GlobSet, GlobSetBuilder},
    grapharch_core::repository::package::CodePackage,
    std::path::{Path, PathBuf},
};

/// Largest manifest read.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
/// Largest `Cargo.lock` read, which names every crate of a large workspace.
const MAX_LOCK_BYTES: u64 = 16 * 1024 * 1024;
/// Most workspace members examined per workspace.
const MAX_MEMBERS: usize = 1024;

/// The packages the manifests of one repository declare, root first.
#[derive(Clone, Debug, Default)]
pub(crate) struct Manifests {
    packages: Vec<CodePackage>, // bounded: MAX_MEMBERS per ecosystem.
}

impl Manifests {
    pub(crate) async fn read(root: &Path) -> Result<Self> {
        let mut packages = Vec::new(); // bounded: MAX_MEMBERS per ecosystem.
        if let Some(text) = read(root, "Cargo.toml").await? {
            let manifest = CargoManifest::parse(&text, "Cargo.toml")?;
            let lock = read_up_to(root, "Cargo.lock", MAX_LOCK_BYTES)
                .await?
                .map(|text| CargoLock::parse(&text))
                .transpose()?
                .unwrap_or_default();
            packages.extend(manifest.package("Cargo.toml", None, &lock)?);
            if let Some(workspace) = &manifest.workspace {
                for member in
                    members(root, &workspace.members, &workspace.exclude)
                        .await?
                {
                    let path = format!("{member}/Cargo.toml");
                    let Some(text) = read(root, &path).await? else {
                        continue
                    };
                    packages.extend(
                        CargoManifest::parse(&text, &path)?.package(
                            &path,
                            Some(workspace),
                            &lock,
                        )?,
                    );
                }
            }
        }
        if let Some(text) = read(root, "pyproject.toml").await? {
            packages.extend(
                pyproject::package(root, &text, "pyproject.toml").await?,
            );
        }
        if let Some(text) = read(root, "package.json").await? {
            let manifest = PackageJson::parse(&text, "package.json")?;
            packages.extend(manifest.package("package.json")?);
            let mut globs = manifest.workspaces.clone();
            if let Some(pnpm) = read(root, "pnpm-workspace.yaml").await? {
                globs.extend(pnpm_packages(&pnpm)?);
            }
            for member in members(root, &globs, &[]).await? {
                let path = format!("{member}/package.json");
                let Some(text) = read(root, &path).await? else {
                    continue
                };
                packages
                    .extend(PackageJson::parse(&text, &path)?.package(&path)?);
            }
        }
        if let Some(text) = read(root, "go.mod").await? {
            packages.extend(go_mod::package(&text, "go.mod")?);
        }
        Ok(Self { packages })
    }

    pub(crate) fn packages(&self) -> &[CodePackage] { &self.packages }

    /// The package one manifest outside the root's workspaces declares,
    /// such as a `package.json` a publish step runs in; `None` when the
    /// file is absent or names no package.
    pub(crate) async fn read_one(
        root: &Path,
        relative: &str,
    ) -> Result<Option<CodePackage>> {
        let Some(text) = read(root, relative).await? else {
            return Ok(None)
        };
        match relative.rsplit('/').next() {
            Some("package.json") => {
                PackageJson::parse(&text, relative)?.package(relative)
            },
            Some("pyproject.toml") => {
                pyproject::package(root, &text, relative).await
            },
            Some("Cargo.toml") => {
                CargoManifest::parse(&text, relative)?.package(
                    relative,
                    None,
                    &CargoLock::default(),
                )
            },
            _ => anyhow::bail!("{relative} is not a package manifest"),
        }
    }

    /// The package that names the repository: the root manifest's package,
    /// else the only workspace member.
    pub(crate) fn primary(&self) -> Option<&CodePackage> {
        self.packages
            .iter()
            .find(|package| !package.manifest.contains('/'))
            .or_else(|| (self.packages.len() == 1).then(|| &self.packages[0]))
    }

    /// A field shared by every package, such as a workspace-wide version.
    pub(crate) fn common<T: PartialEq + Clone>(
        &self,
        field: impl Fn(&CodePackage) -> Option<T>,
    ) -> Option<T> {
        let mut values = self.packages.iter().map(&field);
        let first = values.next()??;
        values
            .all(|value| value.as_ref() == Some(&first))
            .then_some(first)
    }
}

/// The manifest at `relative`, or `None` when it does not exist.
async fn read(root: &Path, relative: &str) -> Result<Option<String>> {
    read_up_to(root, relative, MAX_MANIFEST_BYTES).await
}

/// The file at `relative` of at most `limit` bytes, or `None` when it does not
/// exist.
async fn read_up_to(
    root: &Path,
    relative: &str,
    limit: u64,
) -> Result<Option<String>> {
    let path = root.join(relative);
    let metadata = match async_fs_io::symlink_metadata(&path).await {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == Some(std::io::ErrorKind::NotFound) => {
            return Ok(None);
        },
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_file() {
        return Ok(None);
    }
    ensure!(
        metadata.len() <= limit,
        "{relative} exceeds {limit} bytes"
    );
    Ok(Some(
        async_fs_io::read_string_bounded(&path, limit as usize)
            .await
            .with_context(|| format!("read {relative}"))?,
    ))
}

/// pnpm's `packages:` list.
fn pnpm_packages(text: &str) -> Result<Vec<String>> {
    #[derive(serde::Deserialize)]
    struct Workspace {
        #[serde(default)]
        packages: Vec<String>,
    }
    let workspace: Workspace =
        grapharch_yaml::from_str(text).context("parse pnpm-workspace.yaml")?;
    Ok(workspace.packages)
}

fn globs(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
        ensure!(
            !pattern.starts_with('/') && !pattern.split('/').any(|p| p == ".."),
            "workspace member {pattern} must stay inside the repository"
        );
        builder.add(GlobBuilder::new(pattern).literal_separator(true).build()?);
    }
    Ok(builder.build()?)
}

/// Directories matching the workspace's member globs, sorted.
async fn members(
    root: &Path,
    include: &[String],
    exclude: &[String],
) -> Result<Vec<String>> {
    let (positive, negative): (Vec<String>, Vec<String>) = include
        .iter()
        .cloned()
        .partition(|glob| !glob.starts_with('!'));
    let negative: Vec<String> = negative
        .iter()
        .map(|glob| glob.trim_start_matches('!').to_owned())
        .chain(exclude.iter().cloned())
        .collect();
    if positive.is_empty() {
        return Ok(Vec::new());
    }
    let (include, exclude) = (globs(&positive)?, globs(&negative)?);
    let depth = positive
        .iter()
        .map(|glob| {
            if glob.contains("**") {
                8
            } else {
                glob.trim_matches('/').split('/').count()
            }
        })
        .max()
        .unwrap_or(1);
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut found = Vec::new(); // bounded: MAX_MEMBERS.
        let walker = ignore::WalkBuilder::new(&root)
            .max_depth(Some(depth))
            .require_git(false)
            .follow_links(false)
            .sort_by_file_path(Ord::cmp)
            .filter_entry(|entry| {
                entry.file_name() != "node_modules" &&
                    entry.file_name() != "target"
            })
            .build();
        for entry in walker {
            let entry = entry?;
            if !entry.file_type().is_some_and(|kind| kind.is_dir()) {
                continue;
            }
            let relative: PathBuf =
                entry.path().strip_prefix(&root)?.to_owned();
            let Some(relative) = relative.to_str() else {
                continue
            };
            let relative = relative.replace('\\', "/");
            if relative.is_empty() ||
                !include.is_match(&relative) ||
                exclude.is_match(&relative)
            {
                continue;
            }
            ensure!(
                found.len() < MAX_MEMBERS,
                "workspace exceeds {MAX_MEMBERS} members"
            );
            found.push(relative);
        }
        Ok(found)
    })
    .await?
}
