//! Identifies a file by the innermost repository that holds it.
use {
    super::checkout::{Checkout, portable},
    anyhow::{Context, Result},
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

    /// The files that a build of `project` reads whose sources are the file
    /// `file`, and what it refers to.
    pub async fn around(project: &NamedNode, file: &Path) -> Result<Self> {
        let directory = match file.parent() {
            Some(directory) if !directory.as_os_str().is_empty() => directory,
            _ => Path::new("."),
        };
        Self::of(project, directory).await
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
            None => directory.to_owned(),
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
    /// the project, which calls a repository or a directory other than its
    /// own by the way that leads there, as Git does a submodule.
    fn scope(&self, checkout: &Checkout) -> Result<FileScope> {
        if let Some(url) = checkout.origin.url() {
            return Ok(FileScope::Repository(url.clone()));
        }
        let (project, name) = (&self.project, checkout.origin.as_str());
        if checkout.root == self.own {
            return Ok(FileScope::without_address(project, name));
        }
        let place = Self::way(&self.own, &checkout.root)?;
        Ok(FileScope::of_source(
            project,
            place.as_deref().unwrap_or(name),
            name,
        ))
    }

    /// The way from the directory `from` to the directory `to`, both by their
    /// canonical paths. There is none between two drives of Windows.
    fn way(from: &Path, to: &Path) -> Result<Option<String>> {
        let common = from.ancestors().find(|ancestor| to.starts_with(ancestor));
        let Some(common) = common else {
            return Ok(None)
        };
        let up = from.strip_prefix(common)?.components().count();
        let down = portable(to.strip_prefix(common)?)?;
        let mut parts = vec![".."; up]; // bounded: the parts of one path.
        if !down.is_empty() {
            parts.push(&down);
        }
        Ok(Some(parts.join("/")))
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
