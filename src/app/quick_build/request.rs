//! The `grapharch build` request: discover the source root's configuration,
//! then build the zero-configuration website or the configured publication.
use {
    super::{
        definitions::{ContentRepository, DefinedPublication, FailedPreviews},
        discover,
        hints::SiteHints,
        overlay,
        plain::{Repository, plain},
        planned::PlannedPublication,
        targets::TargetOptions,
    },
    crate::app::{build_output::BuildOutput, site_address::SiteAddress},
    anyhow::{Context, Result, bail, ensure},
    clap::Args,
    grapharch_collectors_git::{
        git::RepositoryOrigin,
        source_checkout::SourceCheckout,
    },
    grapharch_collectors_repository::{
        ForgeAccess,
        RepositoryDiscoverer,
        RepositoryRecord,
        RustSource,
    },
    grapharch_core::{
        Collector,
        build_policy::BuildPolicy,
        dataset::Dataset,
        issue_listing::IssueListing,
        network::Network,
        pdf_name::Edition,
        publication_url::PublicationUrl,
        repository::project::ProjectIri,
        resolved_plan::ResolvedPlan,
        source_link::{CommitId, RepositoryPath},
        source_walk::GRAPHARCH_DIRECTORY,
    },
    grapharch_preview::{Pdfs, ShownPath},
    grapharch_render_engine::output_claim::OutputClaim,
    oxrdf::NamedNode,
    std::{path::PathBuf, sync::Arc},
};

pub(in crate::app) mod references;

/// Build ordinary source files without requiring publication definitions.
#[derive(Args)]
pub struct BuildRequest {
    /// An RDF/Markdown file or directory (defaults to the current directory).
    #[arg(default_value = ".")]
    pub source:  PathBuf,
    /// Parent of the generated site and retained documentation graph
    /// (default: .grapharch/output in the source directory).
    #[arg(short, long)]
    pub output:  Option<PathBuf>,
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
    /// Public URL of the deployed website, ending in a slash (default: the
    /// address that the hosting platform or GitHub Pages gives).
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
    /// Make no network request: use what earlier builds kept, and report
    /// what is missing.
    #[arg(long)]
    pub offline:         bool,
    /// Whether PDFs are compiled now; only a preview defers them.
    #[arg(skip)]
    pub pdfs:            Pdfs,
    /// Whether the website is only shown on this computer.
    #[arg(skip)]
    pub(crate) preview:  bool,
    /// What one publication may hold. Not an option of the command line.
    #[arg(skip)]
    pub(crate) capacity:
        grapharch_core::publication_capacity::PublicationCapacity,
    /// Which earlier output the build may replace.
    #[arg(skip)]
    pub(crate) claim:    OutputClaim,
    /// Which quality issues are printed; the global `--verbose` selects it.
    #[arg(skip)]
    pub listing:         IssueListing,
    /// The showcases a preview keeps between its builds.
    #[arg(skip)]
    pub(crate) gallery:  crate::app::gallery::GalleryMemory,
}

impl BuildOptions {
    /// Git and manifests only: reproducible and network-free.
    pub fn offline() -> Self { Self { offline: true, ..Self::default() } }

    /// The network access of one build: what it learns about hosts, such as
    /// a used up rate limit, is forgotten by the next.
    pub fn network(&self) -> Network {
        let network = if self.offline {
            Network::offline()
        } else {
            Network::online()
        };
        if self.preview {
            network.previewing()
        } else {
            network
        }
    }

    /// The stated public address, else the one that can be found. A preview
    /// has no use for one.
    pub(crate) fn site_address(&self) -> SiteAddress<'_> {
        match &self.site_url {
            Some(url) => SiteAddress::Given(url),
            None if self.preview => SiteAddress::Unneeded,
            None => SiteAddress::Sought,
        }
    }
}

impl BuildRequest {
    /// Collect, plan, and publish; invalid explicit configuration is never
    /// ignored. Content and source errors become quality issues; `policy`
    /// decides, after all output is written, whether they fail the build.
    pub async fn build(&self, policy: BuildPolicy) -> Result<()> {
        let source = async_fs_io::canonicalize(&self.source)
            .await
            .with_context(|| self.source.display().to_string())?;
        let output =
            Box::pin(BuildOutput::of(&source, self.output.as_deref())).await?;
        BuildOutput::announce(&source, output.path()).await?;
        output.begin().await?;
        let request = Self {
            source:  source.clone(),
            output:  Some(output.path().to_owned()),
            options: BuildOptions {
                claim: output.claim(&source).await?,
                ..self.options.clone()
            },
        };
        let site = Box::pin(request.publish(policy)).await?;
        output.complete(site.home()).await?;
        let home =
            async_fs_io::canonicalize(site.home().join("index.html")).await?;
        println!("Open {}", ShownPath::of(&home).await);
        site.conclude(self.options.listing)
    }

    /// Where the build writes, which holds no sources. [`Self::build`] gives
    /// every request that publishes something its output.
    pub(super) fn destination(&self) -> PathBuf {
        self.output
            .clone()
            .unwrap_or_else(|| self.source.join(GRAPHARCH_DIRECTORY))
    }

    /// Retain the complete plan so it can be rendered after source removal.
    /// Specifications built from publication definitions are listed in the
    /// plan, but rendered only by [`Self::build`]. A project that declares
    /// several targets needs a selected one.
    pub async fn collect(&self) -> Result<(Dataset, ResolvedPlan)> {
        let source = async_fs_io::canonicalize(&self.source).await?;
        let planned = self.planned(&source).await?;
        let edition = PlannedPublication::edition(&planned, &source).await;
        let mut planned = planned.into_iter();
        let network = self.options.network();
        let first = planned.next().context("a build publishes something")?;
        ensure!(
            planned.next().is_none(),
            "several targets are declared; choose one with --target"
        );
        match first {
            PlannedPublication::Inferred(hints) => {
                let (dataset, plan, specifications) = self
                    .collect_inferred(
                        source,
                        &hints,
                        &edition,
                        &network,
                        &FailedPreviews::new(),
                    )
                    .await?;
                if let Some(unread) = specifications
                    .iter()
                    .flat_map(|defined| &defined.report.unread)
                    .next()
                {
                    bail!("{unread}")
                }
                Ok((dataset, plan))
            },
            PlannedPublication::Declared { build, definitions, .. } => {
                build
                    .collect(&TargetOptions {
                        root:        &source,
                        definitions: &definitions,
                        options:     &self.options,
                        address:     self.options.site_address(),
                        policy:      BuildPolicy::default(),
                        edition:     &edition,
                        network:     &network,
                    })
                    .await?
                    .single()
            },
        }
    }

    /// The website inferred from the sources, refined by the hints.
    pub(super) async fn collect_inferred(
        &self,
        source: PathBuf,
        hints: &SiteHints,
        edition: &Edition,
        network: &Network,
        failed: &FailedPreviews,
    ) -> Result<(Dataset, ResolvedPlan, Option<DefinedPublication>)> {
        let budget = self
            .options
            .max_sources
            .map(grapharch_core::source_walk::SourceBudget::try_new)
            .transpose()?
            .unwrap_or_default();
        let mut inventory = discover::Inventory::read(
            &source,
            &self.destination(),
            budget,
            hints,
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
                    &grapharch_collectors_image::default_http_image_factory,
                    crate::app::website::SourceConfiguration {
                        collector: Arc::new(configuration),
                        data_root: crate::app::website::DataRoot::ContentRoot,
                        mkdocs_metadata: true,
                        repository: None,
                        extra_collectors: Vec::new(),
                        network: network.clone(),
                        forge: ForgeAccess::Allowed,
                        address: self.options.site_address(),
                        max_prefixes: self.options.max_prefixes,
                        pdfs: self.options.pdfs,
                        edition,
                        omitted: &[],
                        gallery: self.options.gallery.clone(),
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
                    &grapharch_collectors_image::default_http_image_factory,
                    crate::app::website::SourceConfiguration {
                        collector: Arc::new(configuration),
                        data_root: crate::app::website::DataRoot::ContentRoot,
                        mkdocs_metadata: false,
                        repository: None,
                        extra_collectors: Vec::new(),
                        network: network.clone(),
                        forge: ForgeAccess::Allowed,
                        address: self.options.site_address(),
                        max_prefixes: self.options.max_prefixes,
                        pdfs: self.options.pdfs,
                        edition,
                        omitted: &[],
                        gallery: self.options.gallery.clone(),
                    },
                ))
                .await?;
            return Ok((built.dataset, built.plan, None));
        }
        let facts =
            RepositoryDiscoverer::new(ForgeAccess::Allowed, network.clone())
                .discover(&inventory.root)
                .await;
        // Named by the repository, not by where it is checked out, so a
        // build in another directory is the same publication. A copy without
        // Git is named by its package manifests.
        let project: NamedNode = origin
            .project()
            .or_else(|| facts.forge.as_ref().map(ProjectIri::from))
            .unwrap_or_else(ProjectIri::local)
            .into();
        let origin = origin.file(inventory.names.file(source.as_path()).name());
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
        let settings = hints.settings();
        let stated = settings.and_then(overlay::SiteOverlay::address);
        // Settled first, because the specifications of the website have
        // addresses beneath it.
        let address = self
            .options
            .site_address()
            .settle(&inventory.root, network, stated)
            .await;
        let defined = Box::pin(DefinedPublication::read(
            &inventory.root,
            hints.definitions().among(
                &[inventory.files.as_slice(), &hints.own_paths()].concat(),
            ),
            settings,
            ContentRepository {
                name: facts.name().as_deref(),
                forge: facts.forge.as_ref(),
                network,
                failed,
            },
            edition,
            &address,
        ))
        .await?;
        inventory.files.retain(|path| !defined.claims(path));
        if let Some(specifications) = defined.facts(&project)? {
            extra.push(Arc::new(specifications));
        }
        let repository = Repository {
            name: facts.name(),
            package: facts.has_package(),
            web: facts.forge.as_ref().map(|forge| forge.web_url()),
            network: network.clone(),
            address,
            stated,
            pdfs: self.options.pdfs,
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
        extra.extend(hints.collectors(&project, &inventory.files)?);
        let subjects = settings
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
            .or_else(|| settings.and_then(overlay::SiteOverlay::prefixes))
            .unwrap_or_default();
        let (dataset, plan) = Box::pin(plain(
            &inventory,
            project,
            extra,
            &repository,
            hints,
            super::reference_limits::ReferenceLimits {
                subjects,
                prefixes,
                capacity: self.options.capacity,
            },
            super::plain::DefinedSite {
                issues:    &hints.unreported(defined.issues.clone()),
                collected: &defined.collected,
                files:     Some(&defined.files),
            },
        ))
        .await?;
        Ok((dataset, plan, Some(defined)))
    }
}
