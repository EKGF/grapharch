use {
    super::{
        definitions::{DefinitionFiles, PublicationDefinitions},
        hints::SiteHints,
        overlay::SiteOverlay,
    },
    crate::{
        app::own_ontology::OwnOntology,
        registry::collectors::discovered::Reader,
    },
    anyhow::{Result, ensure},
    grapharch_collectors_git::checkouts::{Checkouts, PinnedTree},
    grapharch_core::{
        file_identity::FileIdentifier,
        page::PageFormat,
        source_file::{SourceFile, SourceRoot},
        source_walk::{
            LeftOutSources,
            SourceBudget,
            SourceSelection,
            SourceWalk,
            has_grapharch_directory,
        },
    },
    oxrdf::NamedNode,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

pub(super) struct Inventory {
    pub root:     PathBuf,
    /// The definitions file that the command line names.
    pub defined:  Option<PathBuf>,
    /// What the files are named relative to.
    pub names:    SourceRoot,
    /// The pinned commit that the files are from, when they are not from a
    /// checkout.
    pub pinned:   Option<Arc<PinnedTree>>,
    pub files:    Vec<PathBuf>,
    pub mkdocs:   Option<PathBuf>,
    pub mdbook:   Option<PathBuf>,
    /// Python sources are collected as code: the root has a pyproject.toml.
    pub python:   bool,
    /// The files that discovery had no room for.
    pub left_out: Option<LeftOutSources>,
    /// The GraphArch ontology, whose files are among the files when the
    /// project publishes it.
    pub ontology: Option<Arc<OwnOntology>>,
}
impl Inventory {
    /// The files of a website that the file `defined` configures.
    pub fn configured(
        root: PathBuf,
        names: SourceRoot,
        defined: Option<PathBuf>,
        files: Vec<PathBuf>,
        python: bool,
    ) -> Self {
        Self {
            root,
            defined,
            names,
            pinned: None,
            files,
            mkdocs: None,
            mdbook: None,
            python,
            left_out: None,
            ontology: None,
        }
    }

    /// How the file at `path` is read.
    pub fn readers(&self, path: &Path) -> Result<Vec<Reader>> {
        Ok(Reader::of(
            Path::new(&self.relative(path)?),
            self.python,
        ))
    }

    /// Identifies the files that a build of `project` reads.
    pub async fn identifier(
        &self,
        project: &NamedNode,
    ) -> Result<Arc<dyn FileIdentifier>> {
        Ok(match &self.pinned {
            Some(tree) => tree.clone(),
            None => Arc::new(Checkouts::of(project, &self.root).await?),
        })
    }

    /// The path that a publication gives the file at `path`, with `/`
    /// separators.
    pub fn relative(&self, path: &Path) -> Result<String> {
        grapharch_core::page::source_path(self.root_of(path), path)
    }

    /// The directory that the published path of the file at `path` starts
    /// from.
    pub fn root_of(&self, path: &Path) -> &Path {
        match &self.ontology {
            Some(ontology) if ontology.file(path).is_some() => ontology.root(),
            _ => &self.root,
        }
    }

    /// The file at `path`, as a source to collect.
    pub fn file(&self, path: &Path) -> SourceFile {
        self.ontology
            .as_ref()
            .and_then(|ontology| ontology.file(path))
            .unwrap_or_else(|| self.names.file(path))
    }

    pub async fn read(
        source: &Path,
        output: &Path,
        budget: SourceBudget,
        hints: &SiteHints,
    ) -> Result<Self> {
        let kind = async_fs_io::metadata(source).await?;
        if kind.is_file() {
            ensure!(
                supported(source),
                "unsupported input {}; use Markdown or RDF (.ttl, .rdf, .nt, \
                 .nq, .trig, .n3)",
                source.display()
            );
            return Ok(Self {
                defined:  None,
                root:     source.parent().unwrap().to_owned(),
                names:    SourceRoot::enclosing(source.parent().unwrap())
                    .await?,
                pinned:   None,
                files:    vec![source.to_owned()],
                mkdocs:   None,
                mdbook:   None,
                python:   false,
                left_out: None,
                ontology: None,
            });
        }
        ensure!(
            kind.is_dir(),
            "source must be a file or directory"
        );
        let names = SourceRoot::enclosing(source).await?;
        let settings = hints.settings();
        let mut mkdocs = None;
        for name in MKDOCS {
            let path = source.join(name);
            if async_fs_io::try_exists(&path).await? {
                ensure!(
                    mkdocs.is_none(),
                    "both mkdocs.yml and mkdocs.yaml exist; select one \
                     configuration"
                );
                ensure!(
                    async_fs_io::symlink_metadata(&path).await?.is_file(),
                    "MkDocs configuration must be a regular file"
                );
                mkdocs = Some(path);
            }
        }
        if mkdocs.is_some() {
            return Ok(Self {
                defined: None,
                root: source.to_owned(),
                names: names.clone(),
                pinned: None,
                files: Vec::new(),
                mkdocs,
                mdbook: None,
                python: false,
                left_out: None,
                ontology: None,
            });
        }
        let book = source.join(MDBOOK[0]);
        match async_fs_io::symlink_metadata(&book).await {
            Ok(metadata) => {
                ensure!(
                    metadata.is_file(),
                    "book.toml must be a regular file"
                );
                return Ok(Self {
                    defined:  None,
                    root:     source.to_owned(),
                    names:    names.clone(),
                    pinned:   None,
                    files:    Vec::new(),
                    mkdocs:   None,
                    mdbook:   Some(book),
                    python:   false,
                    left_out: None,
                    ontology: None,
                });
            },
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) => {},
            Err(error) => return Err(error.into()),
        }
        let excluded = if output.is_absolute() {
            output.to_owned()
        } else {
            std::env::current_dir()?.join(output)
        };
        if let Some(docs) = docusaurus_docs(source).await? {
            let SourceSelection { files, left_out } =
                SourceWalk::new(&docs, docusaurus_source)
                    .skipping(excluded)
                    .with_exclusions(
                        settings
                            .map(SiteOverlay::exclusions)
                            .unwrap_or_default(),
                    )
                    .with_budget(budget)
                    .select()
                    .await?;
            return Ok(Self {
                defined: None,
                root: source.to_owned(),
                names: names.clone(),
                pinned: None,
                files,
                mkdocs: None,
                mdbook: None,
                python: false,
                left_out,
                ontology: None,
            });
        }
        let collect_python = is_python(source).await?;
        let root = source.to_owned();
        // The project's own definitions are never a page or data.
        let own = hints.own_paths();
        let SourceSelection { files, left_out } =
            SourceWalk::new(source, move |path| {
                if own.iter().any(|own| own == path) {
                    return false;
                }
                path.strip_prefix(&root).is_ok_and(|relative| {
                    Reader::collects(relative, collect_python)
                })
            })
            .skipping(excluded)
            .with_exclusions(
                settings.map(SiteOverlay::exclusions).unwrap_or_default(),
            )
            .with_budget(budget)
            .with_definitions(PublicationDefinitions)
            .select()
            .await?;
        Ok(Self {
            defined: None,
            root: source.to_owned(),
            names: names.clone(),
            pinned: None,
            files,
            mkdocs: None,
            mdbook: None,
            python: collect_python,
            left_out,
            ontology: None,
        })
    }
}
/// Whether the directory `source` is a Python project, whose code is
/// documented.
pub(crate) async fn is_python(source: &Path) -> Result<bool> {
    match async_fs_io::symlink_metadata(source.join("pyproject.toml")).await {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == Some(std::io::ErrorKind::NotFound) => {
            Ok(false)
        },
        Err(error) => Err(error.into()),
    }
}

/// The configuration files of a Docusaurus site.
pub(super) const DOCUSAURUS: [&str; 6] = [
    "docusaurus.config.js",
    "docusaurus.config.ts",
    "docusaurus.config.mts",
    "docusaurus.config.cts",
    "docusaurus.config.mjs",
    "docusaurus.config.cjs",
];
/// Whether the website of a Docusaurus site uses the file at `path` in docs/.
pub(super) fn docusaurus_source(path: &Path) -> bool {
    PageFormat::of(path).is_some() ||
        grapharch_collectors_image::LocalImageFile::supported(path)
}
async fn docusaurus_docs(source: &Path) -> Result<Option<PathBuf>> {
    let mut found = None;
    for name in DOCUSAURUS {
        let path = source.join(name);
        match async_fs_io::symlink_metadata(&path).await {
            Ok(metadata) => {
                ensure!(
                    metadata.is_file(),
                    "Docusaurus configuration must be a regular file: {}",
                    path.display()
                );
                ensure!(
                    found.is_none(),
                    "multiple Docusaurus configuration files exist"
                );
                found = Some(path);
            },
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) => {},
            Err(error) => return Err(error.into()),
        }
    }
    if found.is_none() {
        return Ok(None);
    }
    let docs = source.join("docs");
    ensure!(
        async_fs_io::try_exists(&docs).await? &&
            async_fs_io::symlink_metadata(&docs).await?.is_dir(),
        "Docusaurus import requires a docs/ directory at the project root"
    );
    Ok(Some(docs))
}

/// The conventional locations of a configuration file, in a source directory.
/// Documentation names the first one.
pub(super) const CONFIGURATION: [&str; 4] = [
    ".grapharch/grapharch.ttl",
    ".grapharch/project.ttl",
    "grapharch.ttl",
    "project.ttl",
];

/// The configuration files of an MkDocs site.
pub(super) const MKDOCS: [&str; 2] = ["mkdocs.yml", "mkdocs.yaml"];
/// The configuration file of an mdBook.
pub(super) const MDBOOK: [&str; 1] = ["book.toml"];

/// Whether `source` or the repository around it has a GraphArch
/// configuration.
pub(crate) async fn is_configured(source: &Path) -> Result<bool> {
    for name in CONFIGURATION {
        if async_fs_io::try_exists(source.join(name)).await? {
            return Ok(true);
        }
    }
    let root = SourceRoot::enclosing(source).await?;
    let root = root.directory();
    if has_grapharch_directory(root).await? {
        return Ok(true);
    }
    let files = SourceWalk::new(root, rdf).select().await?.files;
    Ok(
        match DefinitionFiles::detect(root, &files).await {
            Ok(definitions) => definitions.iter().next().is_some(),
            // Something is configured, and the build reports what is wrong.
            Err(_) => true,
        },
    )
}

/// Whether a path names an ontology or RDF source: an RDF serialization or
/// an OWL 2 structural syntax, which the OWL Collector Suite maps to RDF.
pub(super) fn rdf(path: &Path) -> bool {
    grapharch_rdf_io::rdf::RdfSyntax::discovered(path) ||
        grapharch_rdf_io::rdf::OwlSyntax::discovered(path)
}
fn supported(path: &Path) -> bool {
    rdf(path) || PageFormat::of(path).is_some()
}
