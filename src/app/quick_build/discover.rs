use {
    super::{
        configuration::ConfigurationFile,
        definitions::{DefinitionFiles, PublicationDefinitions},
        overlay::SiteOverlay,
    },
    crate::app::own_ontology::OwnOntology,
    anyhow::{Result, ensure},
    grapharch_core::{
        page::PageFormat,
        repository::resources::Document,
        source_file::{SourceFile, SourceRoot},
        source_walk::{
            GRAPHARCH_DIRECTORY,
            LeftOutSources,
            SourceBudget,
            SourceSelection,
            SourceWalk,
            has_grapharch_directory,
        },
    },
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
        overlay: Option<&SiteOverlay>,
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
        let mut mkdocs = None;
        for name in ["mkdocs.yml", "mkdocs.yaml"] {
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
        ensure!(
            overlay.is_none() || mkdocs.is_none(),
            "a ga:SiteOverlay refines the zero-configuration website of \
             Markdown and RDF sources; this directory is an MkDocs site, so \
             remove the overlay or configure a ga:Project"
        );
        if mkdocs.is_some() {
            return Ok(Self {
                defined: None,
                root: source.to_owned(),
                names: names.clone(),
                files: Vec::new(),
                mkdocs,
                mdbook: None,
                python: false,
                left_out: None,
                ontology: None,
            });
        }
        let book = source.join("book.toml");
        match async_fs_io::symlink_metadata(&book).await {
            Ok(_) if overlay.is_some() => {
                anyhow::bail!(
                    "a ga:SiteOverlay refines the zero-configuration website \
                     of Markdown and RDF sources; this directory is an \
                     mdBook, so remove the overlay or configure a ga:Project"
                )
            },
            Ok(metadata) => {
                ensure!(
                    metadata.is_file(),
                    "book.toml must be a regular file"
                );
                return Ok(Self {
                    defined:  None,
                    root:     source.to_owned(),
                    names:    names.clone(),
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
            ensure!(
                overlay.is_none(),
                "a Docusaurus project cannot use ga:SiteOverlay; configure a \
                 ga:Project"
            );
            let SourceSelection { files, left_out } =
                SourceWalk::new(&docs, |path| {
                    PageFormat::of(path).is_some() ||
                        grapharch_collectors_image::LocalImageFile::supported(
                            path,
                        )
                })
                .skipping(excluded)
                .with_budget(budget)
                .select()
                .await?;
            return Ok(Self {
                defined: None,
                root: source.to_owned(),
                names: names.clone(),
                files,
                mkdocs: None,
                mdbook: None,
                python: false,
                left_out,
                ontology: None,
            });
        }
        let collect_python =
            match async_fs_io::symlink_metadata(source.join("pyproject.toml"))
                .await
            {
                Ok(metadata) => metadata.is_file(),
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) =>
                {
                    false
                },
                Err(error) => return Err(error.into()),
            };
        let root = source.to_owned();
        // The overlay configures the website; it is never a page or data.
        let configuration = overlay.map(|overlay| overlay.file().to_owned());
        let SourceSelection { files, left_out } = SourceWalk::new(source, move |path| {
            if configuration.as_deref() == Some(path) {
                return false;
            }
            quick_source(path) || grapharch_collectors_use_cases::companion(path) || grapharch_collectors_data::api::supported(path) ||
                path.strip_prefix(&root).ok().is_some_and(|relative| {
                    Document::at(relative).is_some() ||
                        grapharch_collectors_data::data_file::DataFormat::of(
                            relative,
                        )
                        .is_some() ||
                        grapharch_collectors_data::data_schema::SchemaLanguage::of(
                            relative,
                        )
                        .is_some() ||
                        (collect_python &&
                            grapharch_collectors_data::python::supported(
                                relative,
                            ))
                })
        })
        .skipping(excluded)
        .with_exclusions(
            overlay.map(SiteOverlay::exclusions).unwrap_or_default(),
        )
        .with_budget(budget)
        .with_definitions(PublicationDefinitions)
        .select()
        .await?;
        Ok(Self {
            defined: None,
            root: source.to_owned(),
            names: names.clone(),
            files,
            mkdocs: None,
            mdbook: None,
            python: collect_python,
            left_out,
            ontology: None,
        })
    }
}
/// The configuration files of a Docusaurus site.
const DOCUSAURUS: [&str; 6] = [
    "docusaurus.config.js",
    "docusaurus.config.ts",
    "docusaurus.config.mts",
    "docusaurus.config.cts",
    "docusaurus.config.mjs",
    "docusaurus.config.cjs",
];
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

/// The configuration file at a conventional location of `source`, if any.
/// One in `.grapharch/` without a statement, such as the file of examples
/// that GraphArch creates, configures nothing.
pub(super) async fn configuration(
    source: &Path,
) -> Result<Option<ConfigurationFile>> {
    if !async_fs_io::metadata(source).await?.is_dir() {
        return Ok(None);
    }
    let mut found = None;
    for name in CONFIGURATION {
        let path = source.join(name);
        match async_fs_io::symlink_metadata(&path).await {
            Ok(metadata) => {
                ensure!(
                    metadata.is_file(),
                    "configuration must be a regular file: {}",
                    path.display()
                );
                let hidden = name.starts_with(GRAPHARCH_DIRECTORY);
                let file = ConfigurationFile::new(path);
                if hidden && file.has_no_statement().await? {
                    continue;
                }
                ensure!(
                    found.is_none(),
                    "multiple GraphArch configuration files exist; select \
                     configuration with an explicit publication command"
                );
                found = Some(file);
            },
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) => {},
            Err(error) => return Err(error.into()),
        }
    }
    Ok(found)
}

/// The configuration files of the other sites that GraphArch imports, which
/// take no site overlay.
const IMPORTED: [&str; 3] = ["mkdocs.yml", "mkdocs.yaml", "book.toml"];

/// Whether `source` or the repository around it has a GraphArch
/// configuration, or `source` is a site that another tool configures and that
/// takes none.
pub(crate) async fn is_configured(source: &Path) -> Result<bool> {
    for name in CONFIGURATION.iter().chain(&IMPORTED).chain(&DOCUSAURUS) {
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
fn quick_source(path: &Path) -> bool {
    supported(path) || grapharch_collectors_image::LocalImageFile::supported(path) ||
        grapharch_collectors_asset::published_artifact::PublishedArtifactFile::is_pdf(
            path,
        )
}
