//! Audited blocking boundary for short, serialized filesystem publication
//! transactions. Lease acquisition, ticket checks, directory promotion, and
//! rollback run together on a blocking worker, including cancellation cleanup.

use {
    super::{
        earlier_output::EarlierOutput,
        model::PublicationManifest,
        output_claim::{OutputClaim, OutputOwner},
    },
    anyhow::{Context, Result, ensure},
    grapharch_core::target_links::TargetLinks,
    serde::{Deserialize, Serialize},
    std::{
        path::{Component, Path, PathBuf},
        sync::Arc,
    },
    tokio::sync::Mutex,
    uuid::Uuid,
};

pub const METADATA_LIMIT: u64 = super::PublicationManifest::MAX_BYTES;

#[derive(Clone, Serialize, Deserialize)]
pub struct Ticket {
    pub session:  String,
    pub sequence: u64,
    pub job:      String,
    pub project:  String,
    pub target:   String,
    /// The identity of the source directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source:   Option<String>,
    /// The output of another target that this one was admitted to replace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<OutputOwner>,
}

/// Create the parents of a target's declared destination beneath `root`,
/// refusing to nest inside another publication without explicit composition.
pub async fn prepare(
    root: &Path,
    destination: &str,
    targets: &TargetLinks,
) -> Result<PathBuf> {
    async_fs_io::ensure_dir(root).await?;
    let root = async_fs_io::canonicalize(root).await?;
    let relative = Path::new(destination);
    ensure!(
        !relative.as_os_str().is_empty() &&
            relative
                .components()
                .all(|component| matches!(component, Component::Normal(_))),
        "invalid target destination"
    );
    let destination = root.join(relative);
    let parent = destination
        .parent()
        .ok_or_else(|| anyhow::anyhow!("target has no parent"))?;
    let mut current = root.clone();
    for component in parent.strip_prefix(&current)?.components() {
        current.push(component);
        match async_fs_io::symlink_metadata(&current).await {
            Ok(metadata) => {
                ensure!(
                    metadata.is_dir() && !metadata.file_type().is_symlink(),
                    "publication parent must be a real directory: {}",
                    current.display()
                )
            },
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) =>
            {
                async_fs_io::create_dir(&current).await?
            },
            Err(error) => return Err(error.into()),
        }
        let within = current
            .strip_prefix(&root)?
            .to_string_lossy()
            .replace('\\', "/");
        ensure!(
            targets.contained_by(&within) ||
                !async_fs_io::try_exists(current.join("manifest.yaml"))
                    .await?,
            "nested target outputs require explicit composition"
        );
    }
    Ok(destination)
}

fn paths(destination: &Path) -> Result<(PathBuf, PathBuf)> {
    let name = destination
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("missing destination name"))?
        .to_string_lossy();
    let parent = destination
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing destination parent"))?;
    Ok((
        parent.join(format!(".grapharch-{name}.lock")),
        parent.join(format!(".grapharch-{name}.request.yaml")),
    ))
}

pub async fn register(
    destination: PathBuf,
    mut ticket: Ticket,
    claim: OutputClaim,
    coordination: Arc<Mutex<()>>,
    nested: Vec<String>,
) -> Result<bool> {
    let guard = coordination.lock_owned().await;
    if nested.is_empty() {
        list_earlier(&destination, &ticket.owner(), &claim).await?;
    }
    async_fs_io::with_blocking_fs(move |filesystem| {
        let _guard = guard;
        let (lock, request) = paths(&destination)?;
        let lease = Lease::acquire(filesystem, lock)?;
        let own = ticket.owner();
        let previous = read_optional::<Ticket>(filesystem, &request)?;
        if let Some(previous) = &previous {
            claim.admit(
                &own,
                &previous.owner(),
                previous.source.as_deref(),
                &destination,
                &request,
            )?;
            recover(filesystem, &destination, previous, &nested)?;
            if previous.session == ticket.session &&
                previous.sequence > ticket.sequence
            {
                lease.release(filesystem)?;
                return Ok(false);
            }
        }
        ticket.source = claim.source().map(str::to_owned);
        ticket.replaces = None;
        if !super::nested::Nested::new(&nested)
            .shell(filesystem, &destination)? &&
            let Some(manifest) = generation(filesystem, &destination)?
        {
            let owner = OutputOwner::of(&manifest);
            if !previous.is_some_and(|previous| previous.holds(&owner)) {
                claim.admit(&own, &owner, None, &destination, &request)?;
            }
            verify(filesystem, &destination, &manifest, &nested)?;
            ticket.replaces = (owner != own).then_some(owner);
        }
        let temporary =
            request.with_extension(format!("{}.tmp", Uuid::new_v4()));
        filesystem.write_new_synced(
            &temporary,
            grapharch_yaml::to_string(&ticket)?.as_bytes(),
        )?;
        filesystem.rename(temporary, request)?;
        lease.release(filesystem)?;
        Ok(true)
    })
    .await
}

/// List the files that an earlier version left out of the manifest at
/// `destination`, as far as the output proves that they are GraphArch's.
async fn list_earlier(
    destination: &Path,
    own: &OutputOwner,
    claim: &OutputClaim,
) -> Result<()> {
    let Some(graph) = claim.graph() else {
        return Ok(())
    };
    let (_, request) = paths(destination)?;
    let previous = async_fs_io::with_blocking_fs(move |filesystem| {
        read_optional::<Ticket>(filesystem, &request)
    })
    .await?;
    let source = previous
        .as_ref()
        .and_then(|ticket| ticket.source.as_deref());
    let Some(earlier) =
        EarlierOutput::find(destination, own, claim, source).await?
    else {
        return Ok(());
    };
    let proven = earlier.proven(graph).await?;
    if proven.is_empty() {
        return Ok(());
    }
    let manifest = earlier.owning(proven)?;
    let destination = destination.to_owned();
    async_fs_io::with_blocking_fs(move |filesystem| {
        let (lock, _) = paths(&destination)?;
        let lease = Lease::acquire(filesystem, lock)?;
        let path = destination.join("manifest.yaml");
        // Another build may have replaced the output in the meantime.
        if read_optional::<PublicationManifest>(filesystem, &path)?
            .is_some_and(|current| current.job == manifest.job)
        {
            let temporary =
                path.with_file_name(format!("manifest.{}.tmp", Uuid::new_v4()));
            filesystem.write_new_synced(
                &temporary,
                grapharch_yaml::to_string(&manifest)?.as_bytes(),
            )?;
            filesystem.rename(temporary, path)?;
        }
        lease.release(filesystem)
    })
    .await
}

pub async fn promote(
    stage: &super::staging::Staging,
    destination: PathBuf,
    ticket: Ticket,
    coordination: Arc<Mutex<()>>,
    nested: Vec<String>,
) -> Result<bool> {
    let guard = coordination.lock_owned().await;
    stage
        .with_native(move |filesystem, stage| {
            let nested = super::nested::Nested::new(&nested);
            let _guard = guard;
            let (lock, request) = paths(&destination)?;
            let lease = Lease::acquire(filesystem, lock)?;
            let current = read_optional::<Ticket>(filesystem, &request)?
                .ok_or_else(|| {
                    anyhow::anyhow!("missing publication request")
                })?;
            if current.job != ticket.job {
                lease.release(filesystem)?;
                return Ok(false);
            }
            let existing = nested.shell(filesystem, &destination)? ||
                held(filesystem, &destination, &current, nested.paths())?;
            let backup = backup_path(&destination, &ticket.job)?;
            if existing {
                // Contained targets keep their outputs in the new generation.
                nested.carry(filesystem, &destination, stage)?;
                filesystem.rename(&destination, &backup)?;
            }
            if let Err(error) = filesystem.rename(stage, &destination) {
                if existing {
                    nested.carry(filesystem, stage, &backup)?;
                    filesystem.rename(&backup, &destination).context(
                        "publication promotion failed and rollback could not \
                         restore the previous output",
                    )?;
                }
                return Err(error.into());
            }
            if existing {
                filesystem.remove_dir_all(backup)?;
            }
            lease.release(filesystem)?;
            Ok(true)
        })
        .await
}

fn backup_path(destination: &Path, job: &str) -> Result<PathBuf> {
    let job = Uuid::parse_str(job)?;
    Ok(destination.with_file_name(format!(".grapharch-backup-{job}")))
}

fn recover(
    filesystem: &async_fs_io::BlockingFs,
    destination: &Path,
    previous: &Ticket,
    nested: &[String],
) -> Result<()> {
    let backup = backup_path(destination, &previous.job)?;
    if !filesystem.try_exists(&backup)? {
        return Ok(());
    }
    ensure!(
        held(filesystem, &backup, previous, nested)?,
        "interrupted promotion has no owned backup"
    );
    if filesystem.try_exists(destination)? {
        ensure!(
            held(filesystem, destination, previous, nested)?,
            "interrupted promotion has an unowned destination"
        );
        let manifest = read_optional::<PublicationManifest>(
            filesystem,
            &destination.join("manifest.yaml"),
        )?
        .ok_or_else(|| anyhow::anyhow!("missing promotion manifest"))?;
        ensure!(
            manifest.job == previous.job,
            "interrupted publication has inconsistent generation metadata"
        );
        filesystem.remove_dir_all(backup)?;
    } else {
        filesystem.rename(backup, destination)?;
    }
    Ok(())
}

/// Whether `destination` exists, and holds what `ticket` may replace.
fn held(
    filesystem: &async_fs_io::BlockingFs,
    destination: &Path,
    ticket: &Ticket,
    nested: &[String],
) -> Result<bool> {
    let Some(manifest) = generation(filesystem, destination)? else {
        return Ok(false);
    };
    ensure!(
        ticket.holds(&OutputOwner::of(&manifest)),
        "another publication owns this output directory"
    );
    verify(filesystem, destination, &manifest, nested)?;
    Ok(true)
}

/// The manifest of the generation at `destination`, or `None` when nothing
/// is there. A directory that no build wrote is an error.
fn generation(
    filesystem: &async_fs_io::BlockingFs,
    destination: &Path,
) -> Result<Option<PublicationManifest>> {
    match filesystem.symlink_metadata(destination) {
        Ok(metadata) => {
            ensure!(
                metadata.is_dir() && !metadata.file_type().is_symlink(),
                "output destination must be a real directory"
            )
        },
        Err(error) if error.kind() == Some(std::io::ErrorKind::NotFound) => {
            return Ok(None)
        },
        Err(error) => return Err(error.into()),
    }
    let manifest = read_optional::<PublicationManifest>(
        filesystem,
        &destination.join("manifest.yaml"),
    )?;
    ensure!(
        manifest.is_some(),
        "refusing to replace an unowned output directory: {}",
        destination.display()
    );
    Ok(manifest)
}

/// Check that `destination` holds only the files that `manifest` lists,
/// ignoring the outputs of the contained targets at the `nested` relative
/// destinations.
fn verify(
    filesystem: &async_fs_io::BlockingFs,
    destination: &Path,
    manifest: &PublicationManifest,
    nested: &[String],
) -> Result<()> {
    ensure!(
        manifest.version == 1,
        "another publication owns this output directory"
    );
    if manifest.renderer == "website" {
        ensure!(
            manifest.files.len() <= super::artifact_budget::MAX_ARTIFACTS,
            "website artifact ownership exceeds budget"
        );
        let mut names = std::collections::HashSet::new();
        for name in &manifest.files {
            validate_artifact_path(name)?;
            ensure!(
                name != "manifest.yaml" && names.insert(name.as_str()),
                "invalid website artifact ownership"
            );
        }
        Tree::new(&names, nested).verify(
            filesystem,
            destination,
            destination,
            &mut 0,
        )?;
    } else {
        ensure!(
            manifest.files.len() <=
                if matches!(
                    manifest.renderer.as_str(),
                    "specification-pages" | "bookshelf"
                ) {
                    grapharch_core::family_limits::PUBLICATION_FILES
                } else {
                    // bounded: 256 image assets plus five fixed artifacts.
                    261
                },
            "publication artifact ownership exceeds budget"
        );
        let mut names = std::collections::HashSet::new();
        for name in &manifest.files {
            validate_artifact_path(name)?;
            let fixed = matches!(
                name.as_str(),
                "index.html" |
                    "style.css" |
                    "main.typ" |
                    "grapharch-icon-licenses.txt"
            ) || (manifest.renderer == "specification" &&
                ((manifest.pdf.as_deref() == Some(name.as_str()) &&
                    grapharch_core::pdf_name::PdfName::is_file_name(
                        name,
                    )) ||
                    super::identity::authority::is_logo_file(name)));
            let book = manifest.renderer == "bookshelf" &&
                (name == "books.json" ||
                    name.strip_prefix("book-").is_some_and(|s| {
                        [".pdf", ".typ", "-navigation.json", "-search.json"]
                            .iter()
                            .any(|suffix| {
                                s.strip_suffix(suffix).is_some_and(|hash| {
                                    hash.len() == 64 &&
                                        hash.bytes()
                                            .all(|b| b.is_ascii_hexdigit())
                                })
                            })
                    }));
            let page = matches!(
                manifest.renderer.as_str(),
                "specification-pages" | "bookshelf"
            ) && (matches!(
                name.as_str(),
                "search-index.json" | "navigation.json"
            ) || super::page_route::PageRoute::parse(name)
                .is_some());
            let image = name.starts_with("assets/") &&
                [".svg", ".png", ".jpg", ".jpeg"]
                    .iter()
                    .any(|extension| name.ends_with(extension));
            ensure!(
                (fixed || image || page || book) && names.insert(name.as_str()),
                "invalid publication artifact ownership"
            );
        }
        Tree::new(&names, nested).verify(
            filesystem,
            destination,
            destination,
            &mut 0,
        )?;
    }
    Ok(())
}

pub fn validate_artifact_path(value: &str) -> Result<()> {
    ensure!(
        !value.is_empty() &&
            value.len() <= 1024 &&
            !value.contains('\\') &&
            value.split('/').count() <=
                if value.starts_with("code/") { 72 } else { 16 } &&
            value.split('/').all(|part| {
                !part.is_empty() &&
                    part != "." &&
                    part != ".." &&
                    part.chars().all(|c| {
                        c.is_ascii_alphanumeric() ||
                            matches!(c, '.' | '-' | '_' | '~')
                    })
            }),
        "invalid website artifact path {value}"
    );
    Ok(())
}

/// The files a publication owns, and every directory that contains one.
struct Tree<'a> {
    files:       &'a std::collections::HashSet<&'a str>,
    /// Destinations of contained targets, which own their outputs.
    nested:      &'a [String],
    directories: std::collections::HashSet<&'a str>, /* bounded: at most 16
                                                      * ancestors of each
                                                      * owned file. */
}

impl<'a> Tree<'a> {
    fn new(
        files: &'a std::collections::HashSet<&'a str>,
        nested: &'a [String],
    ) -> Self {
        let directories = files
            .iter()
            .flat_map(|file| {
                file.match_indices('/').map(|(index, _)| &file[..index])
            })
            .collect();
        Self { files, nested, directories }
    }

    /// A contained target's output or one of its publication records.
    fn contained(&self, name: &str) -> bool {
        self.nested.iter().any(|contained| {
            let (parent, last) =
                contained.rsplit_once('/').unwrap_or(("", contained));
            let prefix = if parent.is_empty() {
                String::new()
            } else {
                format!("{parent}/")
            };
            name == contained ||
                name == format!("{prefix}.grapharch-{last}.lock") ||
                name == format!("{prefix}.grapharch-{last}.request.yaml")
        })
    }

    fn verify(
        &self,
        filesystem: &async_fs_io::BlockingFs,
        root: &Path,
        directory: &Path,
        visited: &mut usize,
    ) -> Result<()> {
        for entry in filesystem.read_dir(directory)? {
            *visited += 1;
            ensure!(
                *visited <= super::artifact_budget::FILESYSTEM_ENTRIES,
                "publication output exceeds filesystem-entry budget"
            );
            let entry = entry?;
            let path = entry.path().to_owned();
            let name = path
                .strip_prefix(root)?
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("non-UTF-8 website artifact"))?
                .replace('\\', "/");
            let kind = entry.kind();
            if self.contained(&name) {
                continue;
            }
            if kind == async_fs_io::DirectoryEntryKind::Directory {
                validate_artifact_path(&name)?;
                ensure!(
                    self.directories.contains(name.as_str()) ||
                        self.nested.iter().any(|contained| {
                            contained.starts_with(&format!("{name}/"))
                        }),
                    "output contains an unowned directory: {name}; move it, \
                     or delete the output directory if you need nothing in it"
                );
                self.verify(filesystem, root, &path, visited)?;
            } else {
                ensure!(
                    kind == async_fs_io::DirectoryEntryKind::File &&
                        (name == "manifest.yaml" ||
                            self.files.contains(name.as_str())),
                    "output contains an unowned artifact: {name}; move it, or \
                     delete the output directory if you need nothing in it"
                );
            }
        }
        Ok(())
    }
}

fn read_optional<T: serde::de::DeserializeOwned>(
    filesystem: &async_fs_io::BlockingFs,
    path: &Path,
) -> Result<Option<T>> {
    let bytes = match filesystem.read_bounded(path, METADATA_LIMIT as usize) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == Some(std::io::ErrorKind::NotFound) => {
            return Ok(None)
        },
        Err(error) => return Err(error.into()),
    };
    Ok(Some(grapharch_yaml::from_slice(&bytes)?))
}

struct Lease {
    guard: async_fs_io::ExclusiveLock,
}

impl Lease {
    fn acquire(
        filesystem: &async_fs_io::BlockingFs,
        path: PathBuf,
    ) -> Result<Self> {
        let guard =
            filesystem.acquire_exclusive_lock(&path).with_context(|| {
                format!(
                    "publication lease is unavailable: {}",
                    path.display()
                )
            })?;
        Ok(Self { guard })
    }

    fn release(self, filesystem: &async_fs_io::BlockingFs) -> Result<()> {
        filesystem.release_exclusive_lock(self.guard)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_idle_lock_file_from_a_previous_process_does_not_block_publication()
    -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = root.path().join("publication.lock");
        async_fs_io::with_blocking_fs(move |filesystem| {
            filesystem.write_bytes(&path, b"")?;
            let first = Lease::acquire(filesystem, path.clone())?;
            assert!(Lease::acquire(filesystem, path.clone()).is_err());
            first.release(filesystem)?;
            assert!(filesystem.metadata(&path)?.is_file());
            Lease::acquire(filesystem, path)?.release(filesystem)
        })
        .await?;
        root.remove().await?;
        Ok(())
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    #[tokio::test]
    async fn interrupted_promotion_restores_the_previous_generation()
    -> Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let destination = root.path().join("spec");
        async_fs_io::create_dir(&destination).await?;
        let manifest = PublicationManifest {
            version:        1,
            project:        "urn:project".into(),
            target:         "urn:target".into(),
            input_revision: "urn:revision".into(),
            plan:           "urn:plan".into(),
            plan_snapshot:  "urn:snapshot".into(),
            scope:          Some("urn:scope".into()),
            profile:        Some("urn:profile".into()),
            renderer:       "html".into(),
            job:            Uuid::new_v4().to_string(),
            diagnostics:    Vec::new(),
            policy:         Default::default(),
            books:          Vec::new(),
            pdf:            None,
            rdf:            None,
            files:          vec!["index.html".into()], /* bounded: the
                                                        * fixture's single
                                                        * artifact. */
        };
        async_fs_io::write_bytes(
            destination.join("manifest.yaml"),
            (grapharch_yaml::to_string(&manifest)?).as_ref(),
        )
        .await?;
        async_fs_io::write_bytes(
            destination.join("index.html"),
            ("Previous valid page").as_ref(),
        )
        .await?;
        let first = Ticket {
            session:  Uuid::new_v4().to_string(),
            sequence: 1,
            job:      Uuid::new_v4().to_string(),
            project:  "urn:project".into(),
            target:   "urn:target".into(),
            source:   None,
            replaces: None,
        };
        let coordination = Arc::new(Mutex::new(()));
        assert!(
            register(
                destination.clone(),
                first.clone(),
                OutputClaim::default(),
                coordination.clone(),
                Vec::new()
            )
            .await?
        );
        let backup = destination
            .with_file_name(format!(".grapharch-backup-{}", first.job));
        async_fs_io::rename(&destination, &backup).await?;
        let next = Ticket {
            sequence: 2,
            job: Uuid::new_v4().to_string(),
            ..first
        };
        assert!(
            register(
                destination.clone(),
                next,
                OutputClaim::default(),
                coordination,
                Vec::new()
            )
            .await?
        );
        assert_eq!(
            async_fs_io::read_string_bounded(
                destination.join("index.html"),
                1024
            )
            .await?,
            "Previous valid page"
        );
        assert!(!async_fs_io::try_exists(backup).await?);
        root.remove().await?;
        Ok(())
    }
    #[tokio::test]
    async fn paginated_ownership_accepts_thousands_of_pages_but_rejects_unowned_files()
    -> Result<()> {
        // Exercise the full derived website inventory, including both authored
        // assets and retained gallery artifacts; three files below are fixed.
        for (renderer, pages) in [
            ("specification-pages", 4200),
            (
                "website",
                super::super::artifact_budget::MAX_ARTIFACTS - 3,
            ),
        ] {
            let directory =
                async_fs_io::TempDir::create(std::env::temp_dir()).await?;
            let root = directory.path().to_owned();
            async_fs_io::with_blocking_fs(move |filesystem| {
                // bounded: fixed fixture inventories at the renderer's artifact
                // budget.
                let mut files = vec![
                    "index.html".into(),
                    "search-index.json".into(),
                    "navigation.json".into(),
                ];
                for i in 0..pages {
                    files.push(format!("page-{i}/index.html"));
                }
                for file in &files {
                    let path = root.join(file);
                    filesystem.ensure_dir(path.parent().unwrap())?;
                    filesystem.write_bytes(path, b"")?;
                }
                let manifest = PublicationManifest {
                    version: 1,
                    project: "urn:project".into(),
                    target: "urn:target".into(),
                    input_revision: "urn:revision".into(),
                    plan: "urn:plan".into(),
                    plan_snapshot: "urn:snapshot".into(),
                    scope: Some("urn:scope".into()),
                    profile: Some("urn:profile".into()),
                    renderer: renderer.into(),
                    job: "fixture".into(),
                    files,
                    books: Vec::new(),
                    pdf: None,
                    rdf: None,
                    policy: Default::default(),
                    diagnostics: Vec::new(),
                };
                filesystem.write_bytes(
                    root.join("manifest.yaml"),
                    grapharch_yaml::to_string(&manifest)?.as_bytes(),
                )?;
                verify(filesystem, &root, &manifest, &[])?;
                filesystem
                    .write_bytes(root.join("notes.txt"), b"keep this file")?;
                assert!(
                    verify(filesystem, &root, &manifest, &[])
                        .unwrap_err()
                        .to_string()
                        .contains("unowned artifact")
                );
                assert_eq!(
                    filesystem
                        .read_string_bounded(root.join("notes.txt"), 1024)?,
                    "keep this file"
                );
                Ok::<_, anyhow::Error>(())
            })
            .await?;
            directory.remove().await?;
        }
        Ok(())
    }
}
