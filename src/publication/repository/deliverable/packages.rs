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
    crate::publication::repository::package::{CodePackage, Ecosystem},
    anyhow::Result,
    std::path::Path,
};

impl CodePackage {
    /// The directory of the package's manifest; `None` at the root.
    pub(super) fn directory(&self) -> Result<Option<RepositoryPath>> {
        self.manifest
            .rsplit_once('/')
            .map(|(directory, _)| RepositoryPath::try_new(directory))
            .transpose()
    }

    /// The registry package, when the manifest allows publishing it and
    /// declares something to install.
    pub(super) fn registry_deliverable(&self) -> Result<Option<Deliverable>> {
        if !self.published || !self.installable {
            return Ok(None);
        }
        let manifest = RepositoryPath::try_new(&self.manifest)?;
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
        let source = match self.ecosystem {
            Ecosystem::Cargo => {
                self.rust_targets
                    .iter()
                    .find(|target| target.kind == "library")
                    .and_then(|target| {
                        RepositoryPath::join(
                            self.directory().ok()?.as_ref(),
                            target.paths.first()?,
                        )
                        .ok()
                    })
            },
            _ => self.directory()?,
        };
        deliverable.add_source(SourceModule::Path(source.unwrap_or(manifest)));
        Ok(Some(deliverable))
    }

    fn describe(&self, deliverable: &mut Deliverable) {
        deliverable.version = self.version.clone();
        deliverable.license = self.license.clone();
        deliverable.package = Some(self.manifest.clone());
    }

    /// Executables: Cargo binary targets whose source exists, npm `bin`
    /// commands, and Python console scripts.
    pub(super) async fn executables(
        &self,
        root: &Path,
    ) -> Result<Vec<Deliverable>> {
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
    match tokio::fs::symlink_metadata(root.join(path.as_str())).await {
        Ok(metadata) => Ok(metadata.is_file() || metadata.is_dir()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}
