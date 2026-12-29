//! Collect the targets that share one collection, with the pipeline their
//! renderer needs: the website pipeline, the ontology-family pipeline, or the
//! project's configured collectors alone for RDF targets.
use {
    super::declared::DeclaredTarget,
    crate::{
        app::{
            ontology_family::{
                FamilySource,
                {self},
            },
            ontology_specification::SpecificationFailure,
            quick_build::{
                DataSources,
                request::BuildOptions,
                unusable_resources::{
                    MORE_DEFINITIONS,
                    RDF_TARGET_DEFINITIONS,
                },
            },
            site_address::SiteAddress,
            website,
        },
        registry::collectors::configured,
    },
    anyhow::{Context, Result, ensure},
    grapharch_collectors_git::{checkouts::Checkouts, git},
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        build_policy::BuildPolicy,
        dataset::Dataset,
        pdf_name::Edition,
        resolved_plan::ResolvedPlan,
        source_file::SourceRoot,
        writer::GraphWriter,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// Targets published from one collection.
#[derive(Clone, Debug)]
pub(in crate::app::quick_build) struct TargetBuild {
    pipeline:  Pipeline,
    /// The targets to publish, in order.
    // bounded: the declared targets.
    publishes: Vec<DeclaredTarget>,
}

#[derive(Clone, Debug)]
enum Pipeline {
    /// A website, with the ontology specifications published beneath it.
    Website {
        // bounded: the declared targets.
        hosted: Vec<DeclaredTarget>,
    },
    /// The sources of an ontology family.
    Family,
    /// The sources that the project's configured collectors name, for the
    /// RDF targets that publish them.
    Files,
}

/// A target that could not be built.
pub(in crate::app::quick_build) struct FailedTarget {
    pub(in crate::app::quick_build) target: DeclaredTarget,
    /// Where it would have been published, relative to the output root.
    pub(in crate::app::quick_build) place:  PathBuf,
    pub(in crate::app::quick_build) error:  String,
}

/// The plans of one build, resolved from one dataset.
pub(in crate::app::quick_build) struct CollectedTargets {
    pub(in crate::app::quick_build) dataset: Dataset,
    // bounded: the declared targets.
    pub(in crate::app::quick_build) plans: Vec<(DeclaredTarget, ResolvedPlan)>,
    /// Specifications published within the website.
    // bounded: the declared targets.
    pub(in crate::app::quick_build) hosted: Vec<DeclaredTarget>,
    /// Specifications left out of the website.
    // bounded: the declared targets.
    pub(in crate::app::quick_build) failed: Vec<FailedTarget>,
}

/// What a target build reads.
pub(in crate::app::quick_build) struct TargetOptions<'a> {
    pub(in crate::app::quick_build) root:        &'a Path,
    /// The project's own definitions, first the file that declares it.
    pub(in crate::app::quick_build) definitions: &'a [PathBuf],
    pub(in crate::app::quick_build) options:     &'a BuildOptions,
    /// The public address of the website, unless it declares one.
    pub(in crate::app::quick_build) address:     SiteAddress<'a>,
    pub(in crate::app::quick_build) policy:      BuildPolicy,
    /// The edition that names the PDFs.
    pub(in crate::app::quick_build) edition:     &'a Edition,
    /// The network access of the build.
    pub(in crate::app::quick_build) network:
        &'a grapharch_core::network::Network,
}

impl TargetOptions<'_> {
    /// The file that declares the project.
    fn first(&self) -> Result<&Path> {
        self.definitions
            .first()
            .map(PathBuf::as_path)
            .context("a declared target has a definitions file")
    }

    /// The other definitions of the project, to collect with it.
    async fn more_definitions(
        &self,
        project: &str,
    ) -> Result<Vec<Arc<dyn Collector>>> {
        let names = SourceRoot::enclosing(self.root).await?;
        let mut collectors: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: `self.definitions`.
        for file in self.definitions.iter().skip(1) {
            collectors.push(Arc::new(RdfFile::new(
                project,
                MORE_DEFINITIONS,
                names.file(file),
            )?));
        }
        Ok(collectors)
    }
}

impl TargetBuild {
    pub(super) fn website(
        site: DeclaredTarget,
        hosted: Vec<DeclaredTarget>,
    ) -> Self {
        Self {
            pipeline:  Pipeline::Website { hosted },
            publishes: vec![site],
        }
    }

    pub(super) fn document(target: DeclaredTarget) -> Self {
        Self {
            pipeline:  Pipeline::Family,
            publishes: vec![target],
        }
    }

    pub(super) fn files(target: DeclaredTarget) -> Self {
        Self {
            pipeline:  Pipeline::Files,
            publishes: vec![target],
        }
    }

    /// Whether the sources collected here are those that the RDF target
    /// `target` publishes.
    pub(super) fn collects_for(&self, target: &DeclaredTarget) -> bool {
        matches!(self.pipeline, Pipeline::Files) &&
            self.publishes[0].project == target.project
    }

    pub(super) fn publish_too(&mut self, target: DeclaredTarget) {
        self.publishes.push(target);
    }

    /// The destination of the first published target.
    pub(in crate::app::quick_build) fn destination(&self) -> &Path {
        &self.publishes[0].destination
    }

    /// This build failed as a whole.
    pub(in crate::app::quick_build) fn failures(
        &self,
        error: &anyhow::Error,
    ) -> Vec<FailedTarget> {
        let hosted = match &self.pipeline {
            Pipeline::Website { hosted } => hosted.as_slice(),
            Pipeline::Family | Pipeline::Files => &[],
        };
        let own = self
            .publishes
            .iter()
            .map(|target| (target, target.destination.clone()));
        let hosted = hosted.iter().map(|target| {
            (
                target,
                self.destination().join(&target.destination),
            )
        });
        own.chain(hosted)
            .map(|(target, place)| {
                FailedTarget {
                    target: target.clone(),
                    place,
                    error: format!("{error:#}"),
                }
            })
            .collect() // bounded: the declared targets.
    }

    pub(in crate::app::quick_build) fn is_website(&self) -> bool {
        matches!(self.pipeline, Pipeline::Website { .. })
    }

    /// Collect the sources and resolve the plan of every published target.
    pub(in crate::app::quick_build) async fn collect(
        &self,
        build: &TargetOptions<'_>,
    ) -> Result<CollectedTargets> {
        let first = &self.publishes[0];
        match &self.pipeline {
            Pipeline::Website { hosted } => {
                Self::require_scope(first, build)?;
                self.collect_website(hosted, build).await
            },
            Pipeline::Family => {
                Self::require_scope(first, build)?;
                Self::collect_family(first, build).await
            },
            Pipeline::Files => self.collect_files(build).await,
        }
    }

    async fn collect_family(
        target: &DeclaredTarget,
        build: &TargetOptions<'_>,
    ) -> Result<CollectedTargets> {
        let source =
            if git::enclosing_repository(build.root, target.project.as_str())
                .await?
                .is_some()
            {
                FamilySource::LocalRepository(build.root)
            } else {
                FamilySource::Directory(build.root)
            };
        let dataset = Dataset::memory()?.with_network(build.network.clone());
        // The family pipeline reads one file; the others are in the graph
        // before it starts.
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let writer = writer.identifying(Arc::new(
            Checkouts::of(&target.project, build.root).await?,
        ));
        let result = async {
            for definitions in
                build.more_definitions(target.project.as_str()).await?
            {
                definitions.collect(&writer).await?;
            }
            anyhow::Ok(())
        }
        .await;
        drop(writer);
        worker.await??;
        result?;
        let built = Box::pin(ontology_family::collect_from(
            dataset,
            source,
            build.first()?,
            target.project.as_str(),
            target.iri.as_str(),
            4,
        ))
        .await?;
        Ok(CollectedTargets {
            dataset: built.dataset,
            plans:   vec![(target.clone(), built.plan)],
            hosted:  Vec::new(),
            failed:  Vec::new(),
        })
    }

    async fn collect_files(
        &self,
        build: &TargetOptions<'_>,
    ) -> Result<CollectedTargets> {
        let project = self.publishes[0].project.as_str();
        let dataset = Dataset::memory()?.with_network(build.network.clone());
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let names = SourceRoot::enclosing(build.root).await?;
        let writer = writer.within(names.clone()).identifying(Arc::new(
            Checkouts::of(&self.publishes[0].project, build.root).await?,
        ));
        let result = async {
            RdfFile::new(
                project,
                RDF_TARGET_DEFINITIONS,
                names.file(build.first()?),
            )?
            .collect(&writer)
            .await?;
            for definitions in build.more_definitions(project).await? {
                definitions.collect(&writer).await?;
            }
            configured::collect(
                build.root,
                &dataset,
                &writer,
                project,
                4,
                &Default::default(),
            )
            .await?;
            let project_id = NamedNode::new(project)?;
            let sources = DataSources::none(build.root, build.first()?).await?;
            let collected = sources.collected(&dataset, &project_id).await?;
            collected.leave_out_unusable(&writer).await?;
            Box::pin(collected.require_complete_assets()).await?;
            let revision =
                Assembler::new(dataset.clone()).assemble(project).await?;
            let planner = TargetPlanner::new(dataset.clone(), revision);
            let mut plans = Vec::new(); // bounded: the declared targets.
            for target in &self.publishes {
                plans.push((
                    target.clone(),
                    planner.resolve(project, &target.iri, &writer).await?,
                ));
            }
            anyhow::Ok(plans)
        }
        .await;
        drop(writer);
        worker.await??;
        Ok(CollectedTargets {
            dataset,
            plans: result?,
            hosted: Vec::new(),
            failed: Vec::new(),
        })
    }

    /// Collect the website. A lenient build leaves out a specification that
    /// cannot be built, so that it does not take the website with it.
    async fn collect_website(
        &self,
        hosted: &[DeclaredTarget],
        build: &TargetOptions<'_>,
    ) -> Result<CollectedTargets> {
        let site = &self.publishes[0];
        let mut omitted: Vec<NamedNode> = Vec::new(); // bounded: `hosted`.
        let mut failed: Vec<FailedTarget> = Vec::new(); // bounded: `hosted`.
        loop {
            let collected = Box::pin(website::collect_with_access(
                build.root,
                build.first()?,
                site.project.as_str(),
                site.iri.as_str(),
                4,
                &grapharch_collectors_image::default_http_image_factory,
                website::WebsiteBuildOptions {
                    network:           build.network.clone(),
                    forge:
                        grapharch_collectors_repository::ForgeAccess::Allowed,
                    families_checkout: build
                        .options
                        .families_checkout
                        .as_deref(),
                    address:           build.address,
                    max_prefixes:      build.options.max_prefixes,
                    pdfs:              build.options.pdfs,
                    edition:           build.edition,
                    omitted:           &omitted,
                    definitions:       build
                        .more_definitions(site.project.as_str())
                        .await?,
                    gallery:           build.options.gallery.clone(),
                },
            ))
            .await;
            let error = match collected {
                Ok(built) => {
                    return Ok(CollectedTargets {
                        dataset: built.dataset,
                        plans: vec![(site.clone(), built.plan)],
                        hosted: hosted
                            .iter()
                            .filter(|target| !omitted.contains(&target.iri))
                            .cloned()
                            .collect(), // bounded: `hosted`.
                        failed,
                    });
                },
                Err(error) => error,
            };
            let specification = error
                .downcast_ref::<SpecificationFailure>()
                .and_then(|failure| {
                    hosted.iter().find(|target| target.iri == failure.0)
                });
            match specification {
                Some(target) if build.policy == BuildPolicy::Lenient => {
                    omitted.push(target.iri.clone());
                    failed.push(FailedTarget {
                        target: target.clone(),
                        place:  site.destination.join(&target.destination),
                        error:  format!("{error:#}"),
                    });
                },
                _ => return Err(error),
            }
        }
    }

    fn require_scope(
        target: &DeclaredTarget,
        build: &TargetOptions<'_>,
    ) -> Result<()> {
        ensure!(
            target.scoped,
            "{} declares ga:Project {}, which replaces the zero-configuration \
             website, so its target {} needs a ga:scope naming a ga:Scope of \
             the subjects to publish. To keep the generated website and only \
             add a theme, a site registry or exclusions, remove the \
             ga:Project and declare those statements on an `a ga:SiteOverlay` \
             resource instead",
            build.first()?.display(),
            target.project,
            target.iri
        );
        Ok(())
    }

    /// The website options need exactly one website to apply to.
    pub(in crate::app::quick_build) fn check_options(
        builds: &[Self],
        options: &BuildOptions,
    ) -> Result<()> {
        let websites = builds.iter().filter(|build| build.is_website()).count();
        ensure!(
            options.max_prefixes.is_none() || websites > 0,
            "--max-prefixes requires a website target"
        );
        if options.site_url.is_some() {
            ensure!(
                websites > 0,
                "--site-url requires a website target"
            );
            ensure!(
                websites == 1,
                "--site-url names the address of one website, and {websites} \
                 are declared; choose one with --target"
            );
        }
        Ok(())
    }
}

impl FailedTarget {
    /// The failure in one line that names the target.
    pub(in crate::app::quick_build) fn message(&self) -> String {
        format!(
            "target {} was not built: {}",
            self.target.iri, self.error
        )
    }
}

impl CollectedTargets {
    /// The only plan of a build that publishes one target.
    pub(in crate::app::quick_build) fn single(
        self,
    ) -> Result<(Dataset, ResolvedPlan)> {
        let mut plans = self.plans.into_iter();
        let (_, plan) = plans.next().context("a build publishes a target")?;
        ensure!(
            plans.next().is_none(),
            "the build publishes several targets"
        );
        Ok((self.dataset, plan))
    }
}
