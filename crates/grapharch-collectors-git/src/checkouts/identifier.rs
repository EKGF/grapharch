//! Identifies a file by the innermost repository that holds it.
use {
    super::checkout::{Checkout, portable},
    anyhow::{Context, Result, bail},
    async_trait::async_trait,
    grapharch_core::file_identity::{
        FileIdentifier,
        FileScope,
        IdentifiedFile,
    },
    oxrdf::NamedNode,
    std::{
        collections::HashMap,
        path::{Path, PathBuf},
        sync::Arc,
    },
    tokio::sync::Mutex,
};

/// Identifies the files that one build reads.
pub struct Checkouts {
    project: NamedNode,
    /// The canonical path of the directory that the build starts from.
    source:  PathBuf,
    /// The root of the repository that holds it, else the directory itself.
    own:     PathBuf,
    known:   Mutex<Known>,
}

/// The repositories read so far.
#[derive(Default)]
struct Known {
    // bounded: the directories of the discovery source budget.
    directories: HashMap<PathBuf, Arc<Scoped>>,
    // bounded: as `directories`.
    roots:       HashMap<PathBuf, Arc<Scoped>>,
}

/// A repository, and what the path of a file is unique in.
struct Scoped {
    checkout: Checkout,
    scope:    FileScope,
}

impl Checkouts {
    /// The files that a build of `project` from the directory `source` reads.
    pub async fn of(project: &NamedNode, source: &Path) -> Result<Self> {
        let source = async_fs_io::canonicalize(source).await?;
        let own = Checkout::innermost(&source)
            .await?
            .unwrap_or_else(|| source.clone());
        Ok(Self {
            project: project.clone(),
            source,
            own,
            known: Mutex::default(),
        })
    }

    /// The repository that holds the directory at the canonical path
    /// `directory`.
    async fn holding(&self, directory: &Path) -> Result<Arc<Scoped>> {
        // Held while a repository is read, so that each is read once.
        let mut known = self.known.lock().await;
        if let Some(scoped) = known.directories.get(directory) {
            return Ok(scoped.clone());
        }
        let root = match Checkout::innermost(directory).await? {
            Some(root) => root,
            None if directory.starts_with(&self.source) => self.own.clone(),
            None => {
                bail!(
                    "it is outside the sources and in no repository, so \
                     nothing tells it from another file with its name"
                )
            },
        };
        let scoped = match known.roots.get(&root) {
            Some(scoped) => scoped.clone(),
            None => {
                let checkout = Checkout::read(root.clone()).await?;
                let scope = self.scope(&checkout)?;
                let scoped = Arc::new(Scoped { checkout, scope });
                known.roots.insert(root, scoped.clone());
                scoped
            },
        };
        known
            .directories
            .insert(directory.to_owned(), scoped.clone());
        Ok(scoped)
    }

    /// What the paths in `checkout` are unique in: its public address, else
    /// the project, which calls a repository within its own by its place
    /// there, as Git does a submodule.
    fn scope(&self, checkout: &Checkout) -> Result<FileScope> {
        if let Some(url) = checkout.origin.url() {
            return Ok(FileScope::Repository(url.clone()));
        }
        let (project, name) = (&self.project, checkout.origin.as_str());
        if checkout.root == self.own {
            return Ok(FileScope::without_address(project, name));
        }
        match checkout.root.strip_prefix(&self.own) {
            Ok(place) => {
                Ok(FileScope::of_source(
                    project,
                    &portable(place)?,
                    name,
                ))
            },
            Err(_) => {
                bail!(
                    "its repository {name} is outside the sources and has no \
                     public remote, so nothing tells its files from those of \
                     another repository with its name"
                )
            },
        }
    }
}

#[async_trait]
impl FileIdentifier for Checkouts {
    async fn identify(&self, file: &Path) -> Result<IdentifiedFile> {
        let name = file.file_name().map(Path::new).unwrap_or(file);
        async {
            let place = Checkout::place(file).await?;
            let directory =
                place.parent().context("a file is in a directory")?;
            let scoped = self.holding(directory).await?;
            let path = scoped.checkout.path(&place)?;
            anyhow::Ok(IdentifiedFile { iri: scoped.scope.file(&path), path })
        }
        .await
        .with_context(|| format!("cannot identify {}", name.display()))
    }
}
