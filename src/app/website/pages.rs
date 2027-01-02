//! Collectors for the authored pages and assets beneath a project's content
//! root, shared by website builds and family builds that publish a website.
use {
    super::discovery,
    crate::{
        app::{
            own_ontology::OwnOntology,
            quick_build::{
                ConfiguredSpecifications,
                DataSources,
                ImportedHints,
            },
        },
        registry::collectors::discovered::{PythonCode, Reader},
    },
    anyhow::{Result, bail, ensure},
    grapharch_collectors_asset::TextAssetFile,
    grapharch_collectors_git::{
        git::{
            RepositoryScan,
            {self},
        },
        source_checkout::SourceCheckout,
    },
    grapharch_collectors_image::LocalImageFile,
    grapharch_collectors_markdown::{
        MarkdownFile,
        MarkdownNotation,
        PageIdentifiers,
        RepositoryInput,
    },
    grapharch_core::{
        Collector,
        dataset::identity,
        mdx::SiteNames,
        repository::resources::Document,
        source_discovery::exclusions::SourceExclusions,
        source_file::SourceRoot,
        source_link::{
            CommitId,
            RepositoryPath,
            {self},
        },
        source_walk::{LeftOutReport, SourceWalk},
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Authored site sources beneath `source`, resolved through the project's
/// `ga:contentSource` (the source root itself when undeclared).
pub(crate) struct SitePages<'a> {
    /// Root against which the content source and include roots resolve.
    pub(crate) source:          &'a Path,
    /// Pinned repository whose blobs identify the files materialized at
    /// `source`.
    pub(crate) repository:      Option<&'a RepositoryScan>,
    pub(crate) mkdocs_metadata: bool,
    /// A discovered file that is configuration rather than content.
    pub(crate) skip:            Option<&'a Path>,
    /// The RDF files the Data chapter collects instead of as downloads.
    pub(crate) data:            Option<&'a DataSources>,
    /// Image files that configured collector uses already retain, by path
    /// beneath `source`, with their declared assets. Pages show them as those
    /// assets and they are not retained a second time.
    pub(crate) configured:      Option<&'a BTreeMap<PathBuf, NamedNode>>,
    /// The hints that refine the website of another tool.
    pub(crate) hints:           Option<ImportedHints<'a>>,
}

impl SitePages<'_> {
    /// What the hints leave out.
    fn excluded(&self) -> SourceExclusions {
        self.hints
            .map(|hints| hints.exclusions())
            .unwrap_or_default()
    }

    /// Whether the file at `path` only configures the website.
    fn configures(&self, path: &Path) -> bool {
        self.hints.is_some_and(|hints| hints.claims(path))
    }

    /// The page a source format designates as the home page, if any.
    async fn home(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Option<String>> {
        let mut rows = view.objects(project, "homeSourcePath").await?;
        let Some(row) = rows.next().await? else {
            return Ok(None);
        };
        let Term::Literal(value) = &row["value"] else {
            bail!("home source path must be a literal")
        };
        ensure!(
            rows.next().await?.is_none(),
            "a project declares at most one home source path"
        );
        Ok(Some(value.value().to_owned()))
    }

    /// The data and RDF files of the whole source tree, not only of its
    /// content root, which the Data chapter collects and pages.
    pub(crate) async fn data_sources(
        &self,
        view: &RevisionView,
        project: &str,
        root: super::DataRoot,
        ontology: Option<Arc<OwnOntology>>,
        python: PythonCode,
    ) -> Result<(DataSources, Vec<LeftOutReport>)> {
        let project = NamedNode::new(project)?;
        let content =
            discovery::content_root(self.source, view, &project).await?;
        let base = self.source.to_owned();
        let walked = python.clone();
        let discovered = SourceWalk::new(self.source, move |path| {
            discovery::website_source(path) ||
                path.strip_prefix(&base).is_ok_and(|relative| {
                    Reader::of(relative, &walked)
                        .into_iter()
                        .any(Reader::is_data)
                })
        })
        .configured(view, &project)
        .await?
        .excluding(self.excluded())
        .select()
        .await?;
        // Query files are no pages; a use case takes the ones it names.
        let queries = SourceWalk::new(
            self.source,
            grapharch_collectors_use_cases::companion,
        )
        .configured(view, &project)
        .await?
        .excluding(self.excluded())
        .select()
        .await?;
        let left_out = [discovered.left_out, queries.left_out]
            .into_iter()
            .flatten()
            .map(|sources| sources.report(&project))
            .collect(); // bounded: two.
        let mut paths = discovered.files;
        paths.extend(queries.files);
        paths.retain(|path| {
            (root == super::DataRoot::SourceTree || path.starts_with(&content)) &&
                !self.configures(path)
        });
        paths.sort();
        let configured =
            ConfiguredSpecifications::from_view(view.dataset(), view, &project)
                .await?;
        // Every file in the directory tree of a use case is kept as it is.
        let every = SourceWalk::new(self.source, |_| true)
            .configured(view, &project)
            .await?
            .excluding(self.excluded());
        let sources = DataSources::configured(
            self.source,
            paths,
            every,
            self.skip,
            &configured,
            ontology,
            python,
        )
        .await?;
        Ok((sources, left_out))
    }

    /// One collector per discovered page or asset, plus the blob provenance of
    /// each file read from a pinned repository.
    pub(crate) async fn collectors(
        &self,
        view: &RevisionView,
        project: &str,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let project_id = NamedNode::new(project)?;
        let content =
            discovery::content_root(self.source, view, &project_id).await?;
        let include_roots =
            discovery::include_roots(self.source, view, &project_id).await?;
        let image_bindings = self
            .bind_configured(
                grapharch_collector_support::diagram_bindings::bindings(
                    view,
                    project,
                    self.source,
                    &content,
                )
                .await?,
                &content,
            )
            .await?;
        let home = Self::home(view, &project_id).await?;
        let notation = MarkdownNotation::of(view, &project_id).await?;
        let discovered =
            discovery::discover(&content, view, &project_id, self.excluded())
                .await?;
        // bounded: the discovery source budget, each source with at most one
        // provenance record.
        let files = SourceRoot::enclosing(self.source).await?;
        let mut work: Vec<Arc<dyn Collector>> = Vec::new();
        if let Some(checkout) =
            self.source_checkout(view, &project_id, &content).await?
        {
            work.push(Arc::new(checkout));
        }
        // The Data chapter reads the same files, and reports those left out.
        if self.data.is_none() &&
            let Some(sources) = discovered.left_out
        {
            work.push(Arc::new(sources.report(&project_id)));
        }
        let names =
            Arc::new(SiteNames::read(&content, &discovered.files).await?);
        if let Some(report) = names.report(&project_id) {
            work.push(Arc::new(report));
        }
        let identifiers =
            PageIdentifiers::read(&content, &files, &discovered.files).await?;
        for path in discovered.files {
            if self.skip == Some(path.as_path()) ||
                self.configures(&path) ||
                self.data.is_some_and(|data| data.contains(&path))
            {
                continue;
            }
            let relative = grapharch_core::page::source_path(&content, &path)?;
            let collector =
                identity("website-collector", &[project, &relative]);
            let blob = if let Some(repository) = self.repository {
                Some(repository.blob(path.strip_prefix(self.source)?).await?)
            } else {
                None
            };
            if let Some(blob) = &blob {
                work.push(blob.provenance_collector());
            }
            let license = discovery::plain_license(Path::new(&relative));
            if license || grapharch_core::page::PageFormat::of(&path).is_some()
            {
                let mut markdown = MarkdownFile::in_site(
                    project,
                    collector.as_str(),
                    content.clone(),
                    files.file(path),
                )?
                .with_default_title()
                .with_mdx_names(names.clone())
                .with_notation(notation)
                .with_identifiers(&identifiers, &relative)
                .with_mkdocs_metadata(self.mkdocs_metadata)
                .with_repository_input(
                    license
                        .then_some(RepositoryInput::Document(Document::License)),
                )
                .with_image_bindings(image_bindings.clone())
                .with_include_roots(include_roots.clone())?;
                if home.as_deref() == Some(relative.as_str()) {
                    markdown = markdown.with_home_route();
                }
                if let Some(blob) = blob {
                    markdown = markdown.copied_from(blob.file());
                }
                work.push(Arc::new(markdown));
            } else if grapharch_collectors_asset::published_artifact::PublishedArtifactFile::is_pdf(&path) {
                work.push(Arc::new(grapharch_collectors_asset::published_artifact::PublishedArtifactFile::pdf(
                    project, path, relative,
                )?));
            } else if LocalImageFile::supported(&path) {
                if let (Some(configured), Some(bound)) =
                    (self.configured, image_bindings.get(&relative)) &&
                    configured.values().any(|asset| asset == bound)
                {
                    // Retained by its configured collector use.
                    continue;
                }
                if let Some(blob) = blob {
                    work.push(blob.image_collector(
                        collector.as_str(),
                        identity("local-image-asset", &[project, &relative]),
                    )?);
                } else {
                    work.push(Arc::new(
                        LocalImageFile::new(project, &content, &path).await?,
                    ));
                }
            } else {
                let mut asset = TextAssetFile::new(
                    project,
                    collector.as_str(),
                    content.clone(),
                    files.file(path),
                )?;
                if let Some(blob) = blob {
                    asset = asset.copied_from(blob.file());
                }
                work.push(Arc::new(asset));
            }
        }
        if let Some(report) = identifiers.report(&project_id) {
            work.push(Arc::new(report));
        }
        Ok(work)
    }

    /// Add the configured image files beneath the content root to the
    /// generated image bindings, keyed by content-relative path.
    async fn bind_configured(
        &self,
        bindings: Arc<BTreeMap<String, NamedNode>>,
        content: &Path,
    ) -> Result<Arc<BTreeMap<String, NamedNode>>> {
        let Some(configured) = self.configured else {
            return Ok(bindings);
        };
        let mut bindings = Arc::unwrap_or_clone(bindings);
        for (path, asset) in configured {
            // Keys are canonical beneath the canonical source root.
            let path = self.source.join(path);
            if !path.starts_with(content) {
                continue;
            }
            let relative = grapharch_core::page::source_path(content, &path)?;
            if let Some(bound) = bindings.insert(relative, asset.clone()) {
                ensure!(
                    &bound == asset,
                    "configured image {} is bound to two assets",
                    path.display()
                );
            }
        }
        Ok(Arc::new(bindings))
    }

    /// The commit and content directory that links to uncollected
    /// repository files resolve against, when the project asks for them.
    async fn source_checkout(
        &self,
        view: &RevisionView,
        project: &NamedNode,
        content: &Path,
    ) -> Result<Option<SourceCheckout>> {
        if view
            .optional(project, source_link::SETTING)
            .await?
            .is_none()
        {
            return Ok(None);
        }
        let (root, commit) = if let Some(repository) = self.repository {
            (self.source.to_owned(), repository.commit.clone())
        } else if let Some(scan) =
            git::enclosing_repository(self.source, project.as_str()).await?
        {
            (scan.root, scan.commit)
        } else {
            anyhow::bail!(
                "ga:{} requires the documentation source to be a Git checkout",
                source_link::SETTING
            )
        };
        Ok(Some(SourceCheckout::new(
            project.clone(),
            CommitId::try_new(&commit)?,
            RepositoryPath::within(&root, content)?,
        )))
    }
}
