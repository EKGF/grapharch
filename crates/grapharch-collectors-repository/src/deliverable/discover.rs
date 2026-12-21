//! Derive a repository's deliverables statically from its manifests,
//! Dockerfiles, POMs and CI workflows.
use {
    super::{
        maven,
        model::{
            Deliverable,
            DeliverableKind,
            DeliverableName,
            Evidence,
            Registry,
            RepositoryPath,
            Runtime,
            SourceModule,
        },
        packages::{PackageDeliverables, exists},
        workflow::{
            Observation,
            Signal,
            {self},
        },
    },
    crate::manifest::Manifests,
    anyhow::{Context, Result, ensure},
    grapharch_core::repository::{forge::ForgeRepository, package::Ecosystem},
    std::{collections::BTreeMap, path::Path},
};

/// Most deliverables recorded per repository.
pub(crate) const MAX_DELIVERABLES: usize = 4096;
/// Most workflow files read.
const MAX_WORKFLOWS: usize = 256;
/// Largest workflow, Dockerfile or POM read.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Deepest directory searched for Dockerfiles and Python manifests.
const MAX_DEPTH: usize = 4;

/// Everything one repository publishes, ordered by kind and name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Deliverables {
    // bounded: MAX_DELIVERABLES.
    items: BTreeMap<(DeliverableKind, String, Option<Runtime>), Deliverable>,
    /// Files that could not be read or parsed, with the reason.
    pub(crate) problems: Vec<String>, // bounded: one per workflow or POM.
}

/// Files found by the bounded repository walk.
#[derive(Default)]
struct Found {
    dockerfiles: Vec<RepositoryPath>, // bounded: walk limit.
    pyprojects:  Vec<RepositoryPath>, // bounded: walk limit.
}

impl Deliverables {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Deliverable> {
        self.items.values()
    }

    fn add(&mut self, deliverable: Deliverable) -> Result<()> {
        let key = deliverable.key();
        if let Some(existing) = self.items.get_mut(&key) {
            existing.merge(deliverable);
            return Ok(());
        }
        ensure!(
            self.items.len() < MAX_DELIVERABLES,
            "repository exceeds {MAX_DELIVERABLES} deliverables"
        );
        self.items.insert(key, deliverable);
        Ok(())
    }

    pub(crate) async fn discover(
        root: &Path,
        manifests: &Manifests,
        forge: Option<&ForgeRepository>,
    ) -> Result<Self> {
        let mut this = Self::default();
        for package in manifests.packages() {
            if let Some(deliverable) =
                package.registry_deliverable(root).await?
            {
                this.add(deliverable)?;
            }
            for executable in package.executables(root).await? {
                this.add(executable)?;
            }
        }
        this.maven(root).await?;
        let found = walk(root).await?;
        for observation in this.workflows(root, forge).await? {
            this.apply(root, observation, forge, &found).await?;
        }
        for dockerfile in found.dockerfiles {
            let built = this.items.values().any(|d| {
                d.kind == DeliverableKind::ContainerImage &&
                    d.sources
                        .contains(&SourceModule::Path(dockerfile.clone()))
            });
            if !built {
                let mut image = Deliverable::new(
                    DeliverableKind::ContainerImage,
                    DeliverableName::try_new(dockerfile.as_str())?,
                    Evidence::new(
                        dockerfile.clone(),
                        "a Dockerfile; no workflow step pushes the image it \
                         builds",
                    ),
                );
                image.add_source(SourceModule::Path(dockerfile));
                this.add(image)?;
            }
        }
        Ok(this)
    }

    async fn maven(&mut self, root: &Path) -> Result<()> {
        let mut pending = vec![RepositoryPath::try_new("pom.xml")?];
        let mut seen = 0;
        while let Some(path) = pending.pop() {
            seen += 1;
            if seen > maven::MAX_MODULES {
                break;
            }
            let Some(text) = read(root, &path).await? else {
                continue
            };
            let pom = match maven::parse(&path, &text) {
                Ok(pom) => pom,
                Err(error) => {
                    self.problems.push(format!("{error:#}"));
                    continue;
                },
            };
            let directory = path.as_str().rsplit_once('/').map(|(d, _)| d);
            for module in pom.modules {
                let module = match directory {
                    Some(d) => format!("{d}/{module}/pom.xml"),
                    None => format!("{module}/pom.xml"),
                };
                if let Ok(module) = RepositoryPath::try_new(&module) {
                    pending.push(module);
                }
            }
            if let Some(artifact) = pom.artifact {
                self.add(artifact)?;
            }
        }
        Ok(())
    }

    async fn workflows(
        &mut self,
        root: &Path,
        forge: Option<&ForgeRepository>,
    ) -> Result<Vec<Observation>> {
        let directory = root.join(".github/workflows");
        let mut names = Vec::new(); // bounded: MAX_WORKFLOWS.
        let mut entries =
            match async_fs_io::DirectoryReader::open(&directory).await {
                Ok(entries) => entries,
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) =>
                {
                    return Ok(Vec::new());
                },
                Err(error) => return Err(error.into()),
            };
        while let Some(entry) = entries.next().await? {
            let name = entry.name().to_owned().to_string_lossy().into_owned();
            if (name.ends_with(".yml") || name.ends_with(".yaml")) &&
                names.len() < MAX_WORKFLOWS
            {
                names.push(name);
            }
        }
        names.sort();
        let mut out = Vec::new(); // bounded: steps of MAX_WORKFLOWS files.
        for name in names {
            let path =
                RepositoryPath::try_new(&format!(".github/workflows/{name}"))?;
            let Some(text) = read(root, &path).await? else {
                continue
            };
            match workflow::observe(&path, &text, forge) {
                Ok(observations) => out.extend(observations),
                Err(error) => self.problems.push(format!("{error:#}")),
            }
        }
        Ok(out)
    }

    async fn apply(
        &mut self,
        root: &Path,
        observation: Observation,
        forge: Option<&ForgeRepository>,
        found: &Found,
    ) -> Result<()> {
        let Observation { signal, evidence } = observation;
        match signal {
            Signal::Publish { ecosystem, directory, package } => {
                let kind = DeliverableKind::of(ecosystem);
                let matches = |d: &Deliverable| {
                    d.kind == kind &&
                        package
                            .as_deref()
                            .is_none_or(|p| d.name.as_str() == p) &&
                        d.package.as_deref().is_some_and(|manifest| {
                            directory.as_ref().is_none_or(|dir| {
                                manifest.rsplit_once('/').map(|(d, _)| d) ==
                                    Some(dir.as_str())
                            })
                        })
                };
                let hits = self.items.values().filter(|d| matches(d)).count();
                // A step that names neither a package nor a directory does
                // not say which of several packages it publishes: only the
                // root package is certain.
                let exact =
                    hits == 1 || package.is_some() || directory.is_some();
                for deliverable in
                    self.items.values_mut().filter(|d| matches(d))
                {
                    deliverable.add_evidence(evidence.clone());
                    deliverable.released |= exact || deliverable.at_root();
                }
                if hits > 0 {
                    return Ok(());
                }
                let candidates: Vec<RepositoryPath> =
                    match (ecosystem, &directory) {
                        (_, Some(dir)) => {
                            vec![RepositoryPath::join(
                                Some(dir),
                                manifest_name(ecosystem),
                            )?]
                        },
                        (Ecosystem::PyPI, None) => found.pyprojects.clone(),
                        _ => Vec::new(),
                    };
                let exact = candidates.len() == 1;
                for manifest in candidates {
                    let Some(package) =
                        Manifests::read_one(root, manifest.as_str()).await?
                    else {
                        continue;
                    };
                    if let Some(mut deliverable) =
                        package.registry_deliverable(root).await?
                    {
                        deliverable.add_evidence(evidence.clone());
                        deliverable.released = exact;
                        self.add(deliverable)?;
                    }
                    for executable in package.executables(root).await? {
                        self.add(executable)?;
                    }
                }
            },
            Signal::Maven => {
                for deliverable in self
                    .items
                    .values_mut()
                    .filter(|d| d.kind == DeliverableKind::MavenArtifact)
                {
                    deliverable.add_evidence(evidence.clone());
                }
            },
            Signal::Image { image, dockerfile } => {
                let mut deliverable = Deliverable::new(
                    DeliverableKind::ContainerImage,
                    DeliverableName::try_new(&image.name())?,
                    evidence,
                );
                deliverable.url = image.page(forge);
                deliverable.registry = Some(Registry::Container(image.host));
                if let Some(dockerfile) = dockerfile &&
                    exists(root, &dockerfile).await?
                {
                    deliverable.add_source(SourceModule::Path(dockerfile));
                }
                self.add(deliverable)?;
            },
            Signal::ReleaseAsset { pattern } => {
                let Ok(name) = DeliverableName::try_new(&pattern) else {
                    return Ok(())
                };
                let mut deliverable = Deliverable::new(
                    DeliverableKind::ReleaseAsset,
                    name,
                    evidence,
                );
                deliverable.registry = Some(Registry::GitHubReleases);
                deliverable.url = forge.and_then(|forge| {
                    url::Url::parse(&format!(
                        "{}/releases",
                        forge.web_url().as_str().trim_end_matches('/')
                    ))
                    .ok()
                });
                self.add(deliverable)?;
            },
        }
        Ok(())
    }
}

fn manifest_name(ecosystem: Ecosystem) -> &'static str {
    match ecosystem {
        Ecosystem::Cargo => "Cargo.toml",
        Ecosystem::Npm => "package.json",
        Ecosystem::PyPI => "pyproject.toml",
        Ecosystem::Go => "go.mod",
    }
}

/// The file at `path`, or `None` when it is not a regular file.
async fn read(root: &Path, path: &RepositoryPath) -> Result<Option<String>> {
    let full = root.join(path.as_str());
    let metadata = match async_fs_io::symlink_metadata(&full).await {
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
        metadata.len() <= MAX_FILE_BYTES,
        "{} exceeds {MAX_FILE_BYTES} bytes",
        path.as_str()
    );
    Ok(Some(
        async_fs_io::read_string_bounded(&full, MAX_FILE_BYTES as usize)
            .await
            .with_context(|| format!("read {}", path.as_str()))?,
    ))
}

fn is_dockerfile(name: &str) -> bool {
    name == "Dockerfile" ||
        name.starts_with("Dockerfile.") ||
        name.ends_with(".Dockerfile") ||
        name.ends_with(".dockerfile")
}

/// Dockerfiles and nested `pyproject.toml` files, honouring ignore files.
async fn walk(root: &Path) -> Result<Found> {
    const MAX_FOUND: usize = 1024;
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut found = Found::default();
        let walker = ignore::WalkBuilder::new(&root)
            .max_depth(Some(MAX_DEPTH))
            .require_git(false)
            .follow_links(false)
            .sort_by_file_path(Ord::cmp)
            .filter_entry(|entry| {
                !matches!(
                    entry.file_name().to_str(),
                    Some("node_modules" | "target" | ".git" | ".venv")
                )
            })
            .build();
        for entry in walker {
            let entry = entry?;
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            let Some(name) = entry.file_name().to_str() else {
                continue
            };
            let relative = entry.path().strip_prefix(&root)?.to_string_lossy();
            let Ok(path) = RepositoryPath::try_new(&relative) else {
                continue
            };
            if is_dockerfile(name) && found.dockerfiles.len() < MAX_FOUND {
                found.dockerfiles.push(path);
            } else if name == "pyproject.toml" &&
                path.as_str().contains('/') &&
                found.pyprojects.len() < MAX_FOUND
            {
                found.pyprojects.push(path);
            }
        }
        Ok(found)
    })
    .await?
}
