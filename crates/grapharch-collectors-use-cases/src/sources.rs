//! The files of a source tree that belong to its use cases.
use {
    crate::{
        binding::{Binding, Defined, Tree},
        companion::{CompanionFile, CompanionKind},
        distribution::UseCaseFile,
        scan::{FileScan, mentions_use_cases},
    },
    anyhow::Result,
    grapharch_core::{
        Collector,
        source_file::SourceRoot,
        source_walk::{LeftOutSources, SourceSelection, SourceWalk},
    },
    grapharch_rdf_io::rdf::RdfSyntax,
    oxrdf::NamedNode,
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Whether a use case tree also takes `path`, which is no RDF file: a
/// SPARQL query, which no other collector reads.
pub fn companion(path: &Path) -> bool {
    CompanionKind::of(path) == Some(CompanionKind::Sparql)
}

/// The files one website's use cases claim. A directory with an RDF file
/// that defines a `uc:UseCase` claims every RDF, Markdown and SPARQL file
/// beneath it, except a file that declares an `owl:Ontology`; use cases
/// defined at the source root itself claim only their own files, not the
/// whole repository, and a file elsewhere of use case or outcome
/// stereotypes claims itself.
///
/// Every other file beneath such a directory, whatever its kind, belongs to
/// the use cases too: it is not read, and is kept as it is.
#[derive(Debug, Default)]
pub struct UseCaseSources {
    root:       PathBuf,
    /// What the files are named relative to; none without files.
    names:      Option<SourceRoot>,
    // bounded: the discovery source budget, in every field below.
    files:      BTreeMap<PathBuf, FileScan>,
    companions: BTreeMap<PathBuf, (CompanionKind, Binding)>,
    /// Query files each RDF file names that do not exist.
    missing:    BTreeMap<PathBuf, Vec<String>>,
    /// RDF files whose implementations have no IRI to bind a query to.
    unnamed:    BTreeMap<PathBuf, Vec<String>>,
    /// The directories of which every file belongs to the use cases.
    trees:      Vec<PathBuf>,
    /// The files that are kept as they are: the claimed ones, and every
    /// file of the trees.
    originals:  BTreeSet<PathBuf>,
}

impl UseCaseSources {
    /// Find the use cases among the `discovered` files beneath `root`.
    pub async fn find(root: &Path, discovered: &[PathBuf]) -> Result<Self> {
        let names = SourceRoot::enclosing(root).await?;
        let mut defining = BTreeMap::new(); // bounded: the source budget.
        for path in discovered.iter().filter(|path| rdf(path)) {
            if !mentions_use_cases(path).await? {
                continue;
            }
            if let Some(scan) = FileScan::read(&names.file(path)).await? &&
                !scan.ontology &&
                (scan.defines_use_case() || scan.stereotypes)
            {
                defining.insert(path.clone(), scan);
            }
        }
        let trees = Self::trees(root, &defining);
        let tree_of = |path: &Path| trees.iter().find(|tree| tree.holds(path));
        let mut files = defining;
        for path in discovered {
            if tree_of(path).is_some() &&
                rdf(path) &&
                !files.contains_key(path) &&
                let Some(scan) = FileScan::read(&names.file(path)).await? &&
                !scan.ontology
            {
                files.insert(path.clone(), scan);
            }
        }
        let own = Tree { root: root.to_owned(), whole: false };
        let documents: BTreeSet<PathBuf> = discovered
            .iter()
            .filter(|path| {
                match CompanionKind::of(path) {
                    Some(CompanionKind::Markdown) => tree_of(path).is_some(),
                    Some(CompanionKind::Sparql) => true,
                    None => false,
                }
            })
            .cloned()
            .collect();
        let mut sources = Self {
            root: root.to_owned(),
            names: Some(names),
            ..Self::default()
        };
        let mut bound: BTreeMap<PathBuf, BTreeSet<NamedNode>> = BTreeMap::new(); // bounded: the claimed files' statements.
        for (path, scan) in &files {
            let tree = tree_of(path).unwrap_or(&own);
            for query in &scan.queries {
                let Some(implementation) = &query.implementation else {
                    sources
                        .unnamed
                        .entry(path.clone())
                        .or_default()
                        .push(query.file_name.clone());
                    continue;
                };
                match tree.query(path, &query.file_name, &documents) {
                    Some(document) => {
                        bound
                            .entry(document)
                            .or_default()
                            .insert(implementation.clone());
                    },
                    None => {
                        sources
                            .missing
                            .entry(path.clone())
                            .or_default()
                            .push(query.file_name.clone());
                    },
                }
            }
        }
        let defined = Defined::of(&files);
        for path in documents {
            let Some(kind) = CompanionKind::of(&path) else {
                continue
            };
            let tree = tree_of(&path);
            let binding = match (kind, bound.remove(&path), tree) {
                (CompanionKind::Sparql, Some(implementations), _) => {
                    Binding::Bound(implementations.into_iter().collect())
                },
                (CompanionKind::Markdown, _, Some(tree)) => {
                    tree.owner(&path, &defined)
                },
                (CompanionKind::Sparql, None, Some(_)) => Binding::Unbound,
                _ => continue,
            };
            sources.companions.insert(path, (kind, binding));
        }
        sources.originals = files
            .keys()
            .chain(sources.companions.keys())
            .cloned()
            .collect();
        sources.trees = trees.into_iter().map(|tree| tree.root).collect();
        sources.files = files;
        Ok(sources)
    }

    /// The topmost directories that define use cases.
    fn trees(root: &Path, defining: &BTreeMap<PathBuf, FileScan>) -> Vec<Tree> {
        let mut trees: Vec<Tree> = Vec::new(); // bounded: the source budget.
        // A parent directory sorts before every directory beneath it.
        let directories: BTreeSet<&Path> = defining
            .iter()
            .filter(|(_, scan)| scan.defines_use_case())
            .filter_map(|(path, _)| path.parent())
            .filter(|directory| *directory != root)
            .collect();
        for directory in directories {
            if !trees.iter().any(|tree| tree.holds(directory)) {
                trees.push(Tree { root: directory.to_owned(), whole: true });
            }
        }
        trees
    }

    pub fn is_empty(&self) -> bool { self.files.is_empty() }

    /// Keep every file of the trees of the use cases as it is, whatever its
    /// kind. `walk` finds the files of the source root, and leaves out what
    /// a discovery leaves out: hidden and `_`-prefixed names, and what Git
    /// or the project ignores. It is not started without a tree. The files
    /// it had no room for are returned.
    pub async fn keep_every_file(
        &mut self,
        walk: SourceWalk,
    ) -> Result<Option<LeftOutSources>> {
        if self.trees.is_empty() {
            return Ok(None);
        }
        let SourceSelection { files, left_out } =
            walk.beneath(self.trees.clone()).select().await?;
        self.originals.extend(files);
        Ok(left_out)
    }

    /// The files whose original bytes are kept, in the order of their paths.
    pub fn originals(&self) -> impl Iterator<Item = &Path> {
        self.originals.iter().map(PathBuf::as_path)
    }

    /// Whether `path` belongs to a use case and to nothing else.
    pub fn claims(&self, path: &Path) -> bool {
        self.files.contains_key(path) || self.companions.contains_key(path)
    }

    /// The claimed RDF files, whose statements an RDF collector reads.
    pub fn rdf_files(&self) -> impl Iterator<Item = &Path> {
        self.files.keys().map(PathBuf::as_path)
    }

    /// One collector per claimed file, which records it as a distribution
    /// of the use case dataset and embeds a companion's text.
    pub fn collectors(
        &self,
        project: &NamedNode,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let mut collectors: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: one per claimed file.
        let Some(names) = &self.names else {
            return Ok(collectors)
        };
        for (path, scan) in &self.files {
            collectors.push(Arc::new(UseCaseFile::new(
                project,
                &self.root,
                names.file(path),
                scan,
                self.missing.get(path).cloned().unwrap_or_default(),
                self.unnamed.get(path).cloned().unwrap_or_default(),
            )?));
        }
        for (path, (kind, binding)) in &self.companions {
            collectors.push(Arc::new(CompanionFile::new(
                project,
                &self.root,
                names.file(path),
                *kind,
                binding.clone(),
            )?));
        }
        Ok(collectors)
    }
}

fn rdf(path: &Path) -> bool { RdfSyntax::discovered(path) }
