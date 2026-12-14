//! Deliverables declared by package manifests: registry packages and the
//! executables they install.
use {
    super::model::{
        Deliverable,
        DeliverableKind,
        DeliverableName,
        Evidence,
        Registry,
        RepositoryPath,
        Runtime,
        SourceModule,
    },
    anyhow::Result,
    grapharch_core::repository::package::{CodePackage, Ecosystem},
    std::path::Path,
};

/// What a package manifest declares the repository delivers. A trait,
/// because `CodePackage` is a core read model and this suite adds the
/// repository-side behaviour.
pub(super) trait PackageDeliverables {
    fn directory(&self) -> Result<Option<RepositoryPath>>;
    async fn registry_deliverable(
        &self,
        root: &Path,
    ) -> Result<Option<Deliverable>>;
    async fn crate_source(&self, root: &Path)
    -> Result<Option<RepositoryPath>>;
    fn describe(&self, deliverable: &mut Deliverable);
    async fn executables(&self, root: &Path) -> Result<Vec<Deliverable>>;
}

impl PackageDeliverables for CodePackage {
    /// The directory of the package's manifest; `None` at the root.
    fn directory(&self) -> Result<Option<RepositoryPath>> {
        self.manifest
            .rsplit_once('/')
            .map(|(directory, _)| RepositoryPath::try_new(directory))
            .transpose()
    }

    /// The registry package, when the manifest allows publishing it and
    /// declares something to install. A crate also needs a library or
    /// binary source in the repository: Cargo cannot package one without.
    async fn registry_deliverable(
        &self,
        root: &Path,
    ) -> Result<Option<Deliverable>> {
        if !self.published || !self.installable {
            return Ok(None);
        }
        let manifest = RepositoryPath::try_new(&self.manifest)?;
        let source = match self.ecosystem {
            Ecosystem::Cargo => {
                let Some(source) = self.crate_source(root).await? else {
                    return Ok(None)
                };
                source
            },
            _ => self.directory()?.unwrap_or_else(|| manifest.clone()),
        };
        let mut deliverable = Deliverable::new(
            DeliverableKind::of(self.ecosystem),
            DeliverableName::try_new(self.name.as_str())?,
            Evidence::new(
                manifest.clone(),
                "the manifest declares a publishable package",
            ),
        );
        deliverable.registry = Some(Registry::of(self.ecosystem));
        deliverable.url = self.registry_page();
        self.describe(&mut deliverable);
        deliverable.add_source(SourceModule::Path(source));
        Ok(Some(deliverable))
    }

    /// The first existing source of the crate's library, else its binaries.
    async fn crate_source(
        &self,
        root: &Path,
    ) -> Result<Option<RepositoryPath>> {
        let directory = self.directory()?;
        let mut targets: Vec<_> = self.rust_targets.iter().collect(); // bounded: the manifest's targets.
        targets.sort_by_key(|target| target.kind != "library");
        for target in targets {
            for path in &target.paths {
                let path = RepositoryPath::join(directory.as_ref(), path)?;
                if exists(root, &path).await? {
                    return Ok(Some(path));
                }
            }
        }
        Ok(None)
    }

    fn describe(&self, deliverable: &mut Deliverable) {
        deliverable.version = self.version.clone();
        deliverable.license = self.license.clone();
        deliverable.package = Some(self.manifest.clone());
    }

    /// Executables: Cargo binary targets whose source exists, npm `bin`
    /// commands, and Python console scripts.
    async fn executables(&self, root: &Path) -> Result<Vec<Deliverable>> {
        let mut out = Vec::new(); // bounded: the manifest's target, bin and script limits.
        let manifest = RepositoryPath::try_new(&self.manifest)?;
        let directory = self.directory()?;
        for target in &self.rust_targets {
            if target.kind != "binary" {
                continue;
            }
            for path in &target.paths {
                let path = RepositoryPath::join(directory.as_ref(), path)?;
                if !exists(root, &path).await? {
                    continue;
                }
                let mut binary = Deliverable::new(
                    DeliverableKind::Binary,
                    DeliverableName::try_new(&target.declared)?,
                    Evidence::new(
                        manifest.clone(),
                        format!(
                            "Cargo binary target built from {}",
                            path.as_str()
                        ),
                    ),
                );
                self.describe(&mut binary);
                binary.runtime = Some(Runtime::Native);
                binary.add_source(SourceModule::Path(path));
                out.push(binary);
                break;
            }
        }
        for (command, path) in &self.npm_bins {
            let Ok(name) = DeliverableName::try_new(command) else {
                continue
            };
            let mut binary = Deliverable::new(
                DeliverableKind::Binary,
                name,
                Evidence::new(
                    manifest.clone(),
                    format!("package.json bin command running {path}"),
                ),
            );
            self.describe(&mut binary);
            binary.runtime = Some(Runtime::NodeJs);
            if let Ok(path) = RepositoryPath::join(directory.as_ref(), path) {
                binary.add_source(SourceModule::Path(path));
            }
            out.push(binary);
        }
        for (command, target) in
            self.python.iter().flat_map(|python| &python.scripts)
        {
            let Ok(name) = DeliverableName::try_new(command) else {
                continue
            };
            let mut binary = Deliverable::new(
                DeliverableKind::Binary,
                name,
                Evidence::new(
                    manifest.clone(),
                    format!("console script running {target}"),
                ),
            );
            self.describe(&mut binary);
            binary.runtime = Some(Runtime::Python);
            if let Some(module) = SourceModule::python(target) {
                binary.add_source(module);
            }
            out.push(binary);
        }
        Ok(out)
    }
}

/// Whether `path` is a regular file or directory in the repository.
pub(super) async fn exists(root: &Path, path: &RepositoryPath) -> Result<bool> {
    match async_fs_io::symlink_metadata(root.join(path.as_str())).await {
        Ok(metadata) => Ok(metadata.is_file() || metadata.is_dir()),
        Err(error) if error.kind() == Some(std::io::ErrorKind::NotFound) => {
            Ok(false)
        },
        Err(error) => Err(error.into()),
    }
}
