//! The `grapharch build` request: discover the source root's configuration,
//! then build the zero-configuration website or the configured publication.
use {
    super::{
        definitions::DefinedPublication,
        discover,
        overlay,
        plain::{Repository, plain},
        planned::PlannedPublication,
        targets::TargetOptions,
    },
    anyhow::{Context, Result, ensure},
    clap::Args,
    grapharch_collectors_git::{
        git::RepositoryOrigin,
        source_checkout::SourceCheckout,
    },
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

pub(super) mod references;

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
    /// Publish only this target of the declared ga:Project (default: every
    /// declared target).
    #[arg(long, value_name = "IRI")]
    pub target:          Option<super::targets::TargetSelector>,
    /// Public URL of the deployed website, ending in a slash.
    #[arg(long, value_name = "URL")]
    pub site_url:        Option<PublicationUrl>,
    /// Most sources discovery selects; the others are left out and reported
    /// (default 16384).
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
    /// The showcases a preview keeps between its builds.
    #[arg(skip)]
    pub(crate) gallery:  crate::app::gallery::GalleryMemory,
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

impl BuildRequest {
    /// Collect, plan, and publish; invalid explicit configuration is never
    /// ignored. Content and source errors become quality issues; `policy`
    /// decides, after all output is written, whether they fail the build.
    pub async fn build(&self, policy: BuildPolicy) -> Result<()> {
        let site = Box::pin(self.publish(policy)).await?;
        println!(
            "Open {}",
            async_fs_io::canonicalize(site.home().join("index.html"))
                .await?
                .display()
        );
        site.conclude()
    }

    /// Retain the complete plan so it can be rendered after source removal.
    /// Specifications built from publication definitions are listed in the
    /// plan, but rendered only by [`Self::build`]. A project that declares
    /// several targets needs a selected one.
    pub async fn collect(&self) -> Result<(Dataset, ResolvedPlan)> {
        let source = async_fs_io::canonicalize(&self.source).await?;
        let mut planned = self.planned(&source).await?.into_iter();
        let first = planned.next().context("a build publishes something")?;
        ensure!(
            planned.next().is_none(),
            "several targets are declared; choose one with --target"
        );
        match first {
            PlannedPublication::Inferred(overlay) => {
                let (dataset, plan, _) =
                    self.collect_inferred(source, overlay).await?;
                Ok((dataset, plan))
            },
            PlannedPublication::Declared { build, definitions, .. } => {
                build
                    .collect(&TargetOptions {
                        root:        &source,
                        definitions: &definitions,
                        options:     &self.options,
                        policy:      BuildPolicy::default(),
                    })
                    .await?
                    .single()
            },
        }
    }

    /// The website inferred from the sources, refined by the overlay.
    pub(super) async fn collect_inferred(
        &self,
        source: PathBuf,
        overlay: Option<overlay::SiteOverlay>,
    ) -> Result<(Dataset, ResolvedPlan, Option<DefinedPublication>)> {
        let budget = self
            .options
            .max_sources
            .map(grapharch_core::source_walk::SourceBudget::try_new)
            .transpose()?
            .unwrap_or_default();
        let mut inventory = discover::Inventory::read(
            &source,
            &self.output,
            budget,
            overlay.as_ref(),
        )
        .await?;
        let origin = RepositoryOrigin::enclosing(&inventory.root).await?;
        if let Some(path) = &inventory.mkdocs {
            let configuration =
                grapharch_collectors_markdown::mkdocs::MkDocs::new(
                    &inventory.root,
                    path,
                    origin.file(inventory.names.file(path).name()),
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
                        omitted:          &[],
                        gallery:          self.options.gallery.clone(),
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
                    origin.file(inventory.names.file(path).name()),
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
                        omitted:          &[],
                        gallery:          self.options.gallery.clone(),
                    },
                ))
                .await?;
            return Ok((built.dataset, built.plan, None));
        }
        // Named by the repository, not by where it is checked out, so a
        // build in another directory is the same publication.
        let origin = origin.file(inventory.names.file(source.as_path()).name());
        let project = identity("quick-project", &[origin.as_str()]);
        let facts = RepositoryDiscoverer::new(self.options.forge_access())
            .discover(&inventory.root)
            .await;
        let mut extra: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: provenance and repository facts.
        if let Some(repository) =
            grapharch_collectors_git::git::enclosing_repository(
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
                origin.as_str().to_owned(),
                &facts,
            )
        {
            extra.push(Arc::new(rust));
        }
        extra.push(Arc::new(RepositoryRecord::new(
            project.clone(),
            origin.as_str().to_owned(),
            facts,
        )));
        if let Some(overlay) = &overlay {
            extra.push(Arc::new(RdfFile::new(
                project.as_str(),
                "urn:grapharch:site-overlay",
                inventory.names.file(overlay.file()),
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
                inventory.names.file(file),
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
