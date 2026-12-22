//! The `grapharch build` request: discover the source root's configuration,
//! then build the zero-configuration website or the configured publication.
use {
    super::{
        configuration,
        definitions::DefinedPublication,
        discover,
        overlay,
        plain::{Repository, plain},
    },
    crate::registry::renderers::{Publication, PublishOutcome, Publisher},
    anyhow::{Result, ensure},
    clap::Args,
    grapharch_collector_scanner::source_checkout::SourceCheckout,
    grapharch_collectors_rdf::RdfFile,
    grapharch_collectors_repository::{
        ForgeAccess,
        RepositoryDiscoverer,
        RepositoryRecord,
        RustSource,
    },
    grapharch_core::{
        Collector,
        build_policy::BuildPolicy,
        dataset::{Dataset, identity},
        publication_url::PublicationUrl,
        resolved_plan::ResolvedPlan,
        source_link::{CommitId, RepositoryPath},
    },
    grapharch_preview::Pdfs,
    std::{path::PathBuf, sync::Arc},
};

mod references;

/// Build ordinary source files without requiring publication definitions.
#[derive(Args)]
pub struct BuildRequest {
    /// An RDF/Markdown file or directory (defaults to the current directory).
    #[arg(default_value = ".")]
    pub source:  PathBuf,
    /// Parent of the generated site and retained documentation graph.
    #[arg(short, long, default_value = "output/grapharch")]
    pub output:  PathBuf,
    #[command(flatten)]
    pub options: BuildOptions,
}

/// How a zero-configuration build treats its repository.
#[derive(Args, Clone, Debug, Default)]
pub struct BuildOptions {
    /// Public URL of the deployed website, ending in a slash.
    #[arg(long, value_name = "URL")]
    pub site_url:        Option<PublicationUrl>,
    /// Most sources discovery selects before failing (default 16384).
    #[arg(long, value_name = "COUNT")]
    pub max_sources:     Option<u64>,
    /// Most named typed subjects the RDF reference documents; the rest are
    /// reported as one quality issue (default: every subject).
    #[arg(long, value_name = "COUNT")]
    pub max_subjects:    Option<u64>,
    /// Most distinct prefix bindings the RDF source files may declare
    /// before the build fails (default 1024).
    #[arg(long, value_name = "COUNT")]
    pub max_prefixes:
        Option<grapharch_documentor_support::prefix_limit::PrefixLimit>,
    /// Never ask the forge API; use Git and package manifests only.
    #[arg(long)]
    pub offline:         bool,
    /// Whether PDFs are compiled now; only a preview defers them.
    #[arg(skip)]
    pub pdfs:            Pdfs,
    /// What one publication may hold. Not an option of the command line.
    #[arg(skip)]
    pub(crate) capacity:
        grapharch_core::publication_capacity::PublicationCapacity,
}

impl BuildOptions {
    /// Git and manifests only: reproducible and network-free.
    pub fn offline() -> Self { Self { offline: true, ..Self::default() } }

    /// An offline build never asks the forge API.
    pub(crate) fn forge_access(&self) -> ForgeAccess {
        if self.offline {
            ForgeAccess::Offline
        } else {
            ForgeAccess::Online
        }
    }

    /// An offline build reads remote images only from the cache.
    pub fn image_cache_mode(&self) -> grapharch_core::remote_image::CacheMode {
        if self.offline {
            grapharch_core::remote_image::CacheMode::CacheOnly
        } else {
            grapharch_core::remote_image::CacheMode::Network
        }
    }
}

/// A complete site and the issues its build found.
pub(crate) struct BuiltSite {
    publication:          Box<Publication>,
    // bounded: each specification publication's issue budget.
    specification_issues: Vec<grapharch_core::diagnostics::Diagnostic>,
}

impl BuiltSite {
    pub(crate) fn directory(&self) -> &std::path::Path {
        &self.publication.directory
    }

    /// Report every issue; fail when the build's policy says so.
    pub(crate) fn conclude(&self) -> Result<()> {
        self.publication.conclude_with(&self.specification_issues)
    }
}

impl BuildRequest {
    /// Collect, plan, and publish; invalid explicit configuration is never
    /// ignored. Content and source errors become quality issues; `policy`
    /// decides, after all output is written, whether they fail the build.
    pub async fn build(&self, policy: BuildPolicy) -> Result<()> {
        let site = Box::pin(self.publish(policy)).await?;
        println!(
            "Open {}",
            async_fs_io::canonicalize(site.directory().join("index.html"))
                .await?
                .display()
        );
        site.conclude()
    }

    /// [`Self::build`] up to its report: the complete site with the issues
    /// found, whatever the policy makes of them.
    pub(crate) async fn publish(
        &self,
        policy: BuildPolicy,
    ) -> Result<BuiltSite> {
        // Sub-builds are boxed: their futures would otherwise nest inline,
        // and a debug build overflows Windows' 1 MiB main-thread stack.
        let (dataset, plan, specifications) =
            Box::pin(self.collect_publication()).await?;
        let publisher = Publisher::new(dataset.clone())
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .with_policy(policy)
            .with_capacity(self.options.capacity)
            .with_pdfs(self.options.pdfs);
        let PublishOutcome::Published(publication) =
            Box::pin(publisher.render(&plan, &self.output)).await?
        else {
            anyhow::bail!("publication was superseded")
        };
        // bounded: each specification publication's issue budget.
        let mut extra_issues = Vec::new();
        if let Some(specifications) = &specifications {
            let skin =
                Box::pin(Publisher::new(dataset.clone()).site_bar_skin(&plan))
                    .await?;
            let project = grapharch_core::view::RevisionView::new(
                dataset.clone(),
                plan.snapshot.clone(),
            )
            .node(&plan.id, "project")
            .await?;
            let view = grapharch_core::view::RevisionView::new(
                dataset.clone(),
                dataset.snapshot_for(project.as_str()).await?,
            );
            let title =
                grapharch_render_engine::page_title(&view, &project).await?;
            extra_issues = Box::pin(specifications.render(
                &publication.directory,
                &title,
                &skin,
                &project,
                &publisher,
            ))
            .await?;
        }
        let graph = self.output.join("documentation.nq");
        dataset.export(graph.clone()).await?;
        // Reference decisions join the documentation graph in their own named
        // graph, so links are queryable beside the content they connect.
        let references = publication
            .directory
            .join(grapharch_core::reference::RECORD_FILE);
        references::append(&graph, &references).await?;
        Ok(BuiltSite { publication, specification_issues: extra_issues })
    }

    /// Retain the complete plan so it can be rendered after source removal.
    /// Specifications built from publication definitions are listed in the
    /// plan, but rendered only by [`Self::build`].
    pub async fn collect(&self) -> Result<(Dataset, ResolvedPlan)> {
        let (dataset, plan, _) = self.collect_publication().await?;
        Ok((dataset, plan))
    }

    async fn collect_publication(
        &self,
    ) -> Result<(Dataset, ResolvedPlan, Option<DefinedPublication>)> {
        let source = async_fs_io::canonicalize(&self.source).await?;
        let budget = self
            .options
            .max_sources
            .map(grapharch_core::source_walk::SourceBudget::try_new)
            .transpose()?
            .unwrap_or_default();
        let overlay = match discover::configuration(&source).await? {
            None => None,
            Some(file) => {
                match file.inspect(&source).await? {
                    configuration::Configuration::Publication => {
                        let (dataset, plan) =
                            Box::pin(self.configured(&source, file.path()))
                                .await?;
                        return Ok((dataset, plan, None));
                    },
                    configuration::Configuration::Overlay(overlay) => {
                        Some(*overlay)
                    },
                }
            },
        };
        let mut inventory = discover::Inventory::read(
            &source,
            &self.output,
            budget,
            overlay.as_ref(),
        )
        .await?;
        if let Some(path) = &inventory.mkdocs {
            let configuration =
                grapharch_collectors_markdown::mkdocs::MkDocs::new(
                    &inventory.root,
                    path,
                )
                .await?;
            let project = configuration.project.clone();
            let target = configuration.target.clone();
            let built =
                Box::pin(crate::app::website::collect_with_configuration(
                    &inventory.root,
                    path,
                    project.as_str(),
                    target.as_str(),
                    4,
                    &|project, request| {
                        grapharch_collectors_image::cached_http_image(
                            project,
                            request,
                            self.options.image_cache_mode(),
                        )
                    },
                    crate::app::website::SourceConfiguration {
                        collector:        Arc::new(configuration),
                        data_root:
                            crate::app::website::DataRoot::ContentRoot,
                        mkdocs_metadata:  true,
                        repository:       None,
                        extra_collectors: Vec::new(),
                        forge:            self.options.forge_access(),
                        site_url:         self.options.site_url.as_ref(),
                        max_prefixes:     self.options.max_prefixes,
                        pdfs:             self.options.pdfs,
                    },
                ))
                .await?;
            return Ok((built.dataset, built.plan, None));
        }
        if let Some(path) = &inventory.mdbook {
            let configuration =
                grapharch_collectors_markdown::mdbook::MdBook::new(
                    &inventory.root,
                    path,
                )
                .await?;
            let project = configuration.project.clone();
            let target = configuration.target.clone();
            let built =
                Box::pin(crate::app::website::collect_with_configuration(
                    &inventory.root,
                    path,
                    project.as_str(),
                    target.as_str(),
                    4,
                    &|project, request| {
                        grapharch_collectors_image::cached_http_image(
                            project,
                            request,
                            self.options.image_cache_mode(),
                        )
                    },
                    crate::app::website::SourceConfiguration {
                        collector:        Arc::new(configuration),
                        data_root:
                            crate::app::website::DataRoot::ContentRoot,
                        mkdocs_metadata:  false,
                        repository:       None,
                        extra_collectors: Vec::new(),
                        forge:            self.options.forge_access(),
                        site_url:         self.options.site_url.as_ref(),
                        max_prefixes:     self.options.max_prefixes,
                        pdfs:             self.options.pdfs,
                    },
                ))
                .await?;
            return Ok((built.dataset, built.plan, None));
        }
        let origin = url::Url::from_file_path(&source)
            .map_err(|_| anyhow::anyhow!("invalid source path"))?;
        let project = identity("quick-project", &[origin.as_str()]);
        let facts = RepositoryDiscoverer::new(self.options.forge_access())
            .discover(&inventory.root)
            .await;
        let mut extra: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: provenance and repository facts.
        if let Some(repository) =
            grapharch_collector_scanner::git::enclosing_repository(
                &inventory.root,
                project.as_str(),
            )
            .await?
        {
            extra.push(repository.provenance);
        }
        if let Some(git) = &facts.git {
            extra.push(Arc::new(SourceCheckout::new(
                project.clone(),
                CommitId::try_new(git.head.as_str())?,
                RepositoryPath::within(&git.root, &inventory.root)?,
            )));
        }
        let defined = Box::pin(DefinedPublication::read(
            &inventory.root,
            &inventory.files,
            overlay
                .as_ref()
                .map_or(&[][..], overlay::SiteOverlay::definitions),
            overlay
                .as_ref()
                .map_or(&[][..], overlay::SiteOverlay::versions),
            facts.name().as_deref(),
        ))
        .await?;
        inventory.files.retain(|path| !defined.claims(path));
        if let Some(specifications) = defined.facts(&project).await? {
            extra.push(Arc::new(specifications));
        }
        let repository = Repository {
            name:     facts.name(),
            package:  facts.has_package(),
            web:      facts.forge.as_ref().map(|forge| forge.web_url()),
            images:   self.options.image_cache_mode(),
            site_url: self.options.site_url.as_ref(),
            pdfs:     self.options.pdfs,
        };
        if source == inventory.root &&
            let Some(rust) = RustSource::new(
                project.clone(),
                &inventory.root,
                origin.to_string(),
                &facts,
            )
        {
            extra.push(Arc::new(rust));
        }
        extra.push(Arc::new(RepositoryRecord::new(
            project.clone(),
            origin.to_string(),
            facts,
        )));
        if let Some(overlay) = &overlay {
            extra.push(Arc::new(RdfFile::new(
                project.as_str(),
                "urn:grapharch:site-overlay",
                overlay.file().to_owned(),
            )?));
        }
        if let Some((_, file)) = &defined.profile {
            ensure!(
                overlay.as_ref().is_none_or(|overlay| !overlay.presents()),
                "the overlay declares a theme, navigation or footer, and the \
                 selected definitions declare the project website's profile; \
                 declare the presentation in one of them"
            );
            extra.push(Arc::new(RdfFile::new(
                project.as_str(),
                "urn:grapharch:site-definitions",
                file.clone(),
            )?));
        }
        let subjects = overlay
            .as_ref()
            .map(overlay::SiteOverlay::subjects)
            .unwrap_or_default()
            .overridden_by(
                self.options
                    .max_subjects
                    .map(super::subject_bound::SubjectBound::try_new)
                    .transpose()?
                    .unwrap_or_default(),
            );
        let prefixes = self
            .options
            .max_prefixes
            .or_else(|| {
                overlay.as_ref().and_then(overlay::SiteOverlay::prefixes)
            })
            .unwrap_or_default();
        let (dataset, plan) = Box::pin(plain(
            &inventory,
            project,
            extra,
            &repository,
            overlay.as_ref(),
            super::reference_limits::ReferenceLimits {
                subjects,
                prefixes,
                capacity: self.options.capacity,
            },
            super::plain::DefinedSite {
                title:     defined.title.as_deref(),
                profile:   defined.profile.as_ref().map(|(profile, _)| profile),
                collected: &defined.collected,
            },
        ))
        .await?;
        Ok((dataset, plan, Some(defined)))
    }
}
