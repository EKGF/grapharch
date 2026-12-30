//! What one build publishes: a list of publications, each collected and
//! rendered on its own, so that one that fails does not take the others with
//! it. A project's declared targets replace the inferred website today; both
//! are entries of this list, so one build can hold both.
use {
    super::{
        definitions::{DefinedPublication, FailedPreview, FailedPreviews},
        edition::StatedEdition,
        hints::{Requested, SiteHints},
        imported::ImportedSite,
        outputs::BuildOutputs,
        overlay::SiteOverlay,
        published::{BuiltSite, PublishedTarget},
        request::{BuildRequest, references},
        targets::{DeclaredTargets, FailedTarget, TargetBuild, TargetOptions},
    },
    crate::{
        app::{graph_placement::GraphPlacement, site_address::SiteAddress},
        registry::renderers::{Publication, PublishOutcome, Publisher},
    },
    anyhow::{Result, bail, ensure},
    grapharch_core::{
        build_policy::BuildPolicy,
        dataset::Dataset,
        diagnostics::Diagnostic,
        pdf_name::Edition,
        resolved_plan::ResolvedPlan,
        source_file::SourceRoot,
        stage_clock::StageClock,
        view::RevisionView,
    },
    grapharch_renderers_website::check_later_links,
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

/// The documentation graph of a build with one publication.
const GRAPH: &str = "documentation.nq";

/// One publication of a build, before its sources are collected.
pub(super) enum PlannedPublication {
    /// The website inferred from the sources, refined by the hints.
    Inferred(Box<SiteHints>),
    /// Targets that a `ga:Project` declares.
    Declared {
        build:       Box<TargetBuild>,
        /// The project's own definitions, first the file that declares it.
        // bounded: the definitions files of one repository.
        definitions: Vec<PathBuf>,
        /// The `ga:edition` of the project.
        edition:     StatedEdition,
        /// Its documentation graph, relative to the output root.
        graph:       PathBuf,
    },
}

impl PlannedPublication {
    fn is_website(&self) -> bool {
        match self {
            Self::Inferred(_) => true,
            Self::Declared { build, .. } => build.is_website(),
        }
    }

    /// The edition that a build of `source` makes of all of `planned`.
    pub(super) async fn edition(planned: &[Self], source: &Path) -> Edition {
        let stated = planned.iter().find_map(|publication| {
            match publication {
                Self::Inferred(hints) => {
                    hints.settings().map(SiteOverlay::edition)
                },
                Self::Declared { edition, .. } => Some(edition),
            }
        });
        StatedEdition::of_build(source, stated).await
    }
}

impl BuildRequest {
    /// The publications of `source`, in the order they are built.
    pub(super) async fn planned(
        &self,
        source: &Path,
    ) -> Result<Vec<PlannedPublication>> {
        let requested = Requested::read(
            source,
            std::path::absolute(self.destination())?,
            ImportedSite::of(source).await?,
        )
        .await?;
        let hints = match requested {
            Requested::Targets(definitions) => {
                return self.declared(source, &definitions).await;
            },
            Requested::Website(hints) => hints,
        };
        if let Some(target) = &self.options.target {
            bail!(
                "--target {target} selects a target of a declared ga:Project, \
                 and {} declares none",
                source.display()
            )
        }
        Ok(vec![PlannedPublication::Inferred(hints)])
    }

    async fn declared(
        &self,
        source: &Path,
        definitions: &[PathBuf],
    ) -> Result<Vec<PlannedPublication>> {
        let declared = DeclaredTargets::read(source, definitions).await?;
        let builds = declared.builds(self.options.target.as_ref())?;
        TargetBuild::check_options(&builds, &self.options)?;
        let alone = builds.len() == 1;
        let mut graphs: Vec<PathBuf> = Vec::new(); // bounded: the builds.
        for build in &builds {
            graphs.push(
                if alone {
                    PathBuf::from(GRAPH)
                } else {
                    // A file beside the targets, so it is in the way of none.
                    // PDF and RDF targets may share a destination.
                    (1..)
                        .map(|number| {
                            let mut name = String::from("documentation");
                            for folder in build.destination() {
                                name.push('.');
                                name.push_str(&folder.to_string_lossy());
                            }
                            if number > 1 {
                                name.push_str(&format!("-{number}"));
                            }
                            name.push_str(".nq");
                            PathBuf::from(name)
                        })
                        .find(|graph| !graphs.contains(graph))
                        .expect("an unused number")
                },
            );
        }
        Ok(builds
            .into_iter()
            .zip(graphs)
            .map(|(build, graph)| {
                PlannedPublication::Declared {
                    build: Box::new(build),
                    definitions: definitions.to_owned(),
                    edition: declared.edition().clone(),
                    graph,
                }
            })
            .collect()) // bounded: the builds.
    }

    /// [`Self::build`] up to its report: everything that was published, with
    /// the issues found, whatever the policy makes of them. A lenient build
    /// goes on after a target that cannot be built.
    pub(crate) async fn publish(
        &self,
        policy: BuildPolicy,
    ) -> Result<BuiltSite> {
        let source = async_fs_io::canonicalize(&self.source).await?;
        let planned = Box::pin(self.planned(&source)).await?;
        let edition = PlannedPublication::edition(&planned, &source).await;
        let network = self.options.network();
        let alone = planned.len() == 1;
        let websites = planned
            .iter()
            .filter(|publication| publication.is_website())
            .count();
        let address = if websites > 1 {
            SiteAddress::Several
        } else {
            self.options.site_address()
        };
        // bounded: the planned publications' targets.
        let mut published = Vec::new();
        let mut failed: Vec<FailedTarget> = Vec::new(); // bounded: as above.
        for publication in planned {
            // Sub-builds are boxed: their futures would otherwise nest inline,
            // and a debug build overflows Windows' 1 MiB main-thread stack.
            match publication {
                PlannedPublication::Inferred(hints) => {
                    published.push(
                        Box::pin(self.publish_inferred(
                            source.clone(),
                            &hints,
                            policy,
                            &edition,
                            &network,
                        ))
                        .await?,
                    );
                },
                PlannedPublication::Declared {
                    build,
                    definitions,
                    graph,
                    ..
                } => {
                    let result = Box::pin(self.publish_declared(
                        &build,
                        &TargetOptions {
                            root: &source,
                            definitions: &definitions,
                            options: &self.options,
                            address,
                            policy,
                            edition: &edition,
                            network: &network,
                        },
                        &graph,
                    ))
                    .await;
                    match result {
                        Ok(built) => {
                            published.extend(built.published);
                            failed.extend(built.failed);
                        },
                        Err(error) if alone => return Err(error),
                        Err(error) => {
                            if policy != BuildPolicy::Lenient {
                                return Err(error.context(format!(
                                    "build {}",
                                    build.destination().display()
                                )));
                            }
                            failed.extend(build.failures(&error));
                        },
                    }
                },
            }
        }
        ensure!(
            !published.is_empty(),
            "no target was built\n{}",
            failed
                .iter()
                .map(FailedTarget::message)
                .collect::<Vec<_>>()
                .join("\n")
        );
        // The overview of the output lists them, wherever that is built.
        let output = SourceRoot::at(
            &async_fs_io::canonicalize(&self.destination()).await?,
        );
        let names = SourceRoot::enclosing(&source).await?;
        for target in &mut failed {
            target.error = names.relative(&output.relative(&target.error));
        }
        BuiltSite::complete(&self.destination(), published, failed).await
    }

    fn publisher(
        &self,
        dataset: &Dataset,
        policy: BuildPolicy,
        edition: &Edition,
    ) -> Publisher {
        Publisher::new(dataset.clone())
            .with_edition(edition.clone())
            .replacing_editions()
            .with_policy(policy)
            .with_capacity(self.options.capacity)
            .with_pdfs(self.options.pdfs)
            .with_claim(
                self.options
                    .claim
                    .clone()
                    .recorded_in(self.destination().join(GRAPH)),
            )
    }

    /// Render `plan`, whose publication cannot have been superseded.
    async fn render(
        &self,
        publisher: &Publisher,
        plan: &ResolvedPlan,
    ) -> Result<Box<Publication>> {
        let mut clock = StageClock::start();
        let outcome =
            Box::pin(publisher.render(plan, &self.destination())).await?;
        clock.lap("render");
        match outcome {
            PublishOutcome::Published(publication) => Ok(publication),
            PublishOutcome::Superseded => {
                bail!("publication was superseded")
            },
        }
    }

    /// Export the documentation graph to `graph`, beneath the output root.
    /// Reference decisions join it in their own named graph, so links are
    /// queryable beside the content they connect.
    async fn export<'a>(
        &self,
        dataset: &Dataset,
        graph: &Path,
        publications: impl IntoIterator<Item = &'a Publication>,
    ) -> Result<PathBuf> {
        let mut clock = StageClock::start();
        let graph = self.destination().join(graph);
        dataset.export(graph.clone()).await?;
        for publication in publications {
            references::append(
                &graph,
                &publication
                    .directory
                    .join(grapharch_core::reference::RECORD_FILE),
            )
            .await?;
        }
        clock.lap("export");
        Ok(graph)
    }

    async fn publish_inferred(
        &self,
        source: PathBuf,
        hints: &SiteHints,
        policy: BuildPolicy,
        edition: &Edition,
        network: &grapharch_core::network::Network,
    ) -> Result<PublishedTarget> {
        let mut failed = FailedPreviews::new();
        loop {
            let built = Box::pin(self.attempt_inferred(
                &source, hints, policy, edition, network, &failed,
            ))
            .await;
            match built {
                Ok(built) => return Ok(built),
                // The website lists every version, so it is built again
                // without the one that cannot be rendered. This ends: a
                // preview fails only once.
                Err(error) => {
                    match error.downcast_ref::<FailedPreview>() {
                        Some(preview)
                            if !failed.contains_key(&preview.number) =>
                        {
                            let number = preview.number;
                            failed.insert(
                                number,
                                format!("{:#}", error.root_cause()),
                            );
                        },
                        _ => return Err(error),
                    }
                },
            }
        }
    }

    async fn attempt_inferred(
        &self,
        source: &Path,
        hints: &SiteHints,
        policy: BuildPolicy,
        edition: &Edition,
        network: &grapharch_core::network::Network,
        failed: &FailedPreviews,
    ) -> Result<PublishedTarget> {
        let mut clock = StageClock::start();
        let (dataset, plan, specifications) = Box::pin(self.collect_inferred(
            source.to_owned(),
            hints,
            edition,
            network,
            failed,
        ))
        .await?;
        BuildOutputs::inferred(
            &dataset,
            &plan,
            specifications.as_ref(),
            policy,
            edition,
        )
        .await?
        .record(&dataset)
        .await?;
        clock.lap("plan");
        // The website's manifest lists what its specifications publish.
        let publisher =
            self.publisher(&dataset, policy, edition).owning_contained();
        let mut publication = self.render(&publisher, &plan).await?;
        let mut specification_issues = match &specifications {
            None => Vec::new(),
            Some(specifications) => {
                Box::pin(Self::publish_specifications(
                    specifications,
                    &dataset,
                    &plan,
                    &mut publication,
                    &publisher,
                ))
                .await?
            },
        };
        let graph = self
            .export(&dataset, Path::new(GRAPH), [&*publication])
            .await?;
        GraphPlacement::retain_declared(&dataset, &mut publication, &graph)
            .await?;
        // Everything is written now.
        specification_issues.extend(check_later_links(&mut publication).await?);
        let name = Self::title(&dataset, &publication).await?;
        Ok(PublishedTarget::inferred(
            publication,
            name,
            specification_issues,
            hints.names(),
            specifications
                .map(|specifications| specifications.report)
                .unwrap_or_default(),
        ))
    }

    /// Render the specifications that the inferred website lists. Returns
    /// each publication's issue budget.
    async fn publish_specifications(
        specifications: &DefinedPublication,
        dataset: &Dataset,
        plan: &ResolvedPlan,
        publication: &mut Publication,
        publisher: &Publisher,
    ) -> Result<Vec<Diagnostic>> {
        let skin =
            Box::pin(Publisher::new(dataset.clone()).site_bar_skin(plan))
                .await?;
        let project = RevisionView::new(dataset.clone(), plan.snapshot.clone())
            .node(&plan.id, "project")
            .await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        let title = grapharch_render_engine::title(&view, &project).await?;
        Box::pin(specifications.render(
            publication,
            &title,
            &skin,
            &project,
            publisher,
        ))
        .await
    }

    /// The title of the target of `publication`.
    async fn title(
        dataset: &Dataset,
        publication: &Publication,
    ) -> Result<String> {
        grapharch_render_engine::title(
            &RevisionView::new(
                dataset.clone(),
                NamedNode::new(&publication.manifest.input_revision)?,
            ),
            &NamedNode::new(&publication.manifest.target)?,
        )
        .await
    }

    async fn publish_declared(
        &self,
        build: &TargetBuild,
        options: &TargetOptions<'_>,
        graph: &Path,
    ) -> Result<PublishedBuild> {
        let mut clock = StageClock::start();
        let collected = Box::pin(build.collect(options)).await?;
        if let Some(outputs) =
            BuildOutputs::declared(&collected, options.policy, options.edition)
                .await?
        {
            outputs.record(&collected.dataset).await?;
        }
        clock.lap("plan");
        let publisher = self.publisher(
            &collected.dataset,
            options.policy,
            options.edition,
        );
        let mut published = Vec::new(); // bounded: the build's targets.
        let mut failed = collected.failed;
        let alone = collected.plans.len() == 1;
        let mut hosted = Some(collected.hosted);
        for (target, plan) in collected.plans {
            match self.render(&publisher, &plan).await {
                Ok(publication) => {
                    let name =
                        Self::title(&collected.dataset, &publication).await?;
                    published.push(PublishedTarget::declared(
                        target,
                        hosted.take().unwrap_or_default(),
                        publication,
                        name,
                    ));
                },
                Err(error)
                    if !alone && options.policy == BuildPolicy::Lenient =>
                {
                    failed.push(FailedTarget {
                        place: target.destination.clone(),
                        target,
                        error: format!("{error:#}"),
                    });
                },
                Err(error) => return Err(error),
            }
        }
        if published.is_empty() {
            return Ok(PublishedBuild { published, failed });
        }
        let graph = self
            .export(
                &collected.dataset,
                graph,
                published.iter().map(PublishedTarget::publication),
            )
            .await?;
        for target in &mut published {
            GraphPlacement::retain_declared(
                &collected.dataset,
                target.publication_mut(),
                &graph,
            )
            .await?;
        }
        Ok(PublishedBuild { published, failed })
    }
}

/// What one build of declared targets came to.
struct PublishedBuild {
    // bounded: the build's targets.
    published: Vec<PublishedTarget>,
    // bounded: the build's targets.
    failed:    Vec<FailedTarget>,
}
