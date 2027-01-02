//! Collect an unconfigured tree of Markdown, RDF and images as one website.
use {
    super::{
        definitions::DefinitionFiles,
        discover,
        document,
        graph_source::GraphSource,
        hints::{Publication, SiteHints},
        overlay,
        subproject::HomeClaims,
        use_case_files::UseCaseFiles,
    },
    crate::{
        app::{site_address::SettledAddress, website::ComposedHome},
        registry::{
            collectors::loose_code::LooseSources,
            documentors::{ProjectDocumentor, ProjectDocumentors},
        },
    },
    anyhow::{Result, ensure},
    grapharch_collectors_image::LocalImageFile,
    grapharch_collectors_markdown::{
        GeneratedMarkdownFiles,
        MarkdownFile,
        PageIdentifiers,
        RepositoryInput,
    },
    grapharch_collectors_repository::{ForgeAccess, RepositoryFamilies},
    grapharch_core::{
        Collector,
        UnreadableSource,
        collect_all,
        dataset::{Dataset, identity},
        mdx::SiteNames,
        publication_url::PublicationUrl,
        repository::resources::Document,
        resolved_plan::ResolvedPlan,
        site_issue::{IssueRecorder, SiteIssue},
        source_walk::{LooseCode, SourceWalk},
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
    std::{path::Path, sync::Arc},
};

/// What the zero-configuration defaults take from the repository facts.
pub(super) struct Repository<'a> {
    /// The public address of the website, unless the project states it.
    pub(super) address:           SettledAddress,
    /// The address of the website that the project states.
    pub(super) stated:            Option<&'a PublicationUrl>,
    pub(super) name:              Option<String>,
    pub(super) package:           bool,
    pub(super) web:               Option<url::Url>,
    /// The network access of the build.
    pub(super) network:           grapharch_core::network::Network,
    /// Whether the build may ask the forge.
    pub(super) forge:             ForgeAccess,
    /// A checkout of the root of the repository families.
    pub(super) families_checkout: Option<&'a Path>,
    /// Whether PDFs are compiled now.
    pub(super) pdfs:              grapharch_preview::Pdfs,
}

/// What the selected publication definitions contribute to the site: the
/// title and profile of the project website it stands for.
#[derive(Clone, Copy, Default)]
pub(super) struct DefinedSite<'a> {
    pub(super) issues:    &'a [SiteIssue],
    /// Files the definitions' specifications collect.
    pub(super) collected: &'a [String],
    pub(super) files:     Option<&'a DefinitionFiles>,
}

/// Collect an unconfigured tree of Markdown, RDF and images as one website.
pub(super) async fn plain(
    inventory: &discover::Inventory,
    project: NamedNode,
    extra: Vec<Arc<dyn Collector>>,
    repository: &Repository<'_>,
    hints: &SiteHints,
    limits: grapharch_documentors_rdf::ReferenceLimits,
    defined: DefinedSite<'_>,
) -> Result<(Dataset, ResolvedPlan)> {
    // The files of use cases are one dataset with pages of its own.
    let settings = hints.settings();
    let every = SourceWalk::new(&inventory.root, |_| true).with_exclusions(
        settings
            .map(overlay::SiteOverlay::exclusions)
            .unwrap_or_default(),
    );
    let (use_cases, ordinary) = UseCaseFiles::split(inventory, every).await?;
    let inventory = &ordinary;
    let notation = settings
        .map(overlay::SiteOverlay::notation)
        .unwrap_or_default();
    let profile = identity("quick-profile", &[project.as_str()]);
    let claims = HomeClaims::read(&inventory.root, &inventory.files).await?;
    let home = super::project_home::ProjectHome::find(
        &inventory.root,
        &inventory.files,
        &claims,
    )?;
    let target = identity("quick-target", &[project.as_str()]);
    let dataset = Dataset::memory()?.with_network(repository.network.clone());
    let mut clock = grapharch_core::stage_clock::StageClock::start();
    let files = inventory.identifier(&project).await?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 16, 4 * 1024 * 1024)?;
    let writer = writer.within(inventory.names.clone()).identifying(files);
    let result = async {
        let names = Arc::new(
            SiteNames::read(&inventory.root, &inventory.files).await?,
        );
        let identifiers = PageIdentifiers::read(
            &inventory.root,
            &inventory.names,
            &inventory.files,
        )
        .await?;
        let mut inputs: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: the discovery source budget.
        for path in &inventory.files {
            let mut data_only = false;
            if grapharch_collectors_data::api::supported(path) {
                inputs.push(Arc::new(grapharch_collectors_data::api::ApiFile::new(&project, &inventory.root, inventory.names.file(path))?));
                data_only = true;
            }
            if let Some(data) = grapharch_collectors_data::data_file::DataFile::new(
                &project,
                &inventory.root,
                inventory.names.file(path),
            )? {
                inputs.push(Arc::new(data));
                data_only = true;
            }
            // The code of a Python project is code: its home is Code.
            let relative =
                grapharch_core::page::source_path(&inventory.root, path)?;
            let python = inventory.python.holds(Path::new(&relative));
            if inventory.python.allows_schema(Path::new(&relative)) && let Some(schema) = grapharch_collectors_data::data_schema::SchemaFile::new(
                &project,
                &inventory.root,
                inventory.names.file(path),
            )? {
                inputs.push(Arc::new(schema));
                data_only = true;
            }
            // Data and schema files are not pages, unless they are also RDF
            // or collected Python code.
            if data_only && !discover::rdf(path) && !python {
                continue;
            }
            let collector =
                identity("quick-source", &[project.as_str(), &relative]);
            let repository_document = Document::at(Path::new(&relative));
            if repository_document.is_some() ||
                grapharch_core::page::PageFormat::of(path).is_some()
            {
                inputs.push(Arc::new(
                    MarkdownFile::in_site(
                        project.as_str(),
                        collector.as_str(),
                        inventory.root.clone(),
                        inventory.names.file(path),
                    )?
                    .with_default_title()
                    .with_mdx_names(names.clone())
                    .with_notation(notation)
                    .with_identifiers(&identifiers, &relative)
                    .with_route_if(
                        home.is_some() &&
                            super::project_home::ProjectHome::moves_readme(
                                &relative,
                            ),
                        super::project_home::README_ROUTE,
                    )
                    .with_address_of_file_if(claims.elsewhere(path))
                    .with_repository_input(
                        repository_document
                            .map(RepositoryInput::Document)
                            .or_else(|| {
                                (relative == "README.md" || relative == "README.mdx")
                                    .then_some(RepositoryInput::Readme)
                            }),
                    ),
                ));
            } else if python {
                inputs.push(Arc::new(grapharch_collectors_data::python::PythonFile::new(
                    &project,
                    &collector,
                    inventory.names.file(path),
                    relative,
                )?.leaving_models(inventory.python.leaves_models())));
            } else if grapharch_collectors_asset::published_artifact::PublishedArtifactFile::is_pdf(path) {
                inputs.push(Arc::new(grapharch_collectors_asset::published_artifact::PublishedArtifactFile::pdf(
                    project.as_str(), path.clone(), relative,
                )?));
            } else {
                // A file its collector refuses is reported and left out.
                let made: Result<Arc<dyn Collector>> =
                    if LocalImageFile::supported(path) {
                        LocalImageFile::new(
                            project.as_str(),
                            &inventory.root,
                            path,
                        )
                        .await
                        .map(|image| Arc::new(image) as _)
                    } else {
                        GraphSource::new(
                            project.as_str(),
                            collector.as_str(),
                            inventory.names.file(path),
                        )
                        .await
                        .map(|graph| {
                            Arc::new(graph
                                    .retaining_text()
                                    .content()
                                    .with_part(defined.files.and_then(|files| files.content(path)))) as _
                        })
                    };
                inputs.push(made.unwrap_or_else(|error| {
                    Arc::new(UnreadableSource::new(
                        project.as_str(),
                        collector.as_str(),
                        inventory.names.file(path).name(),
                        &error,
                    ))
                }));
            }
        }
        inputs.extend(
            LooseSources {
                project: &project,
                root:    &inventory.root,
                files:   &inventory.files,
                python:  &inventory.python,
                rule:    &LooseCode::default(),
            }
            .collectors()
            .await?,
        );
        if let Some(report) = names.report(&project) {
            inputs.push(Arc::new(report));
        }
        if let Some(report) = identifiers.report(&project) {
            inputs.push(Arc::new(report));
        }
        if let Some(left_out) = &inventory.left_out {
            inputs.push(Arc::new(left_out.clone().report(&project)));
        }
        inputs.extend(use_cases.collectors(inventory, &project).await?);
        inputs.extend(extra);
        collect_all(inputs, &writer, 4).await?;
        let data = use_cases.processors(inventory, &project)?;
        super::unusable_resources::CollectedData::new(
            &dataset, &project, inventory, data.clone(),
        )
        .await?
        .leave_out_unusable(&writer)
        .await?;
        clock.lap("collect");
        let snapshot = dataset.snapshot_collected_for(project.as_str()).await?;
        let view = RevisionView::new(dataset.clone(), snapshot.clone());
        hints
            .refine(&view, &writer, Publication {
                project: &project,
                target:  &target,
                profile: &profile,
            }, &inventory.files, None)
            .await?;
        if hints.collects() {
            crate::registry::collectors::configured::collect(
                &inventory.root,
                &dataset,
                &writer,
                project.as_str(),
                4,
                &Default::default(),
            )
            .await?;
            super::unusable_resources::CollectedData::new(
                &dataset,
                &project,
                inventory,
                data.clone(),
            )
            .await?
            .leave_out_unusable(&writer)
            .await?;
        }
        let collected = super::unusable_resources::CollectedData::new(
            &dataset, &project, inventory, data,
        )
        .await?;
        Box::pin(collected.require_complete_assets()).await?;
        let snapshot = dataset.snapshot_collected_for(project.as_str()).await?;
        let view = RevisionView::new(dataset.clone(), snapshot);
        let title = match settings.and_then(overlay::SiteOverlay::title) {
            Some(title) => title.to_owned(),
            None => {
                document::title(
                    &dataset,
                    &view,
                    inventory,
                    repository.name.as_deref(),
                    repository.package,
                )
                .await?
            },
        };
        let brand = super::brand_assets::BrandAssets::discover(
            inventory,
            settings.map_or_else(
                overlay::BrandDiscovery::all,
                overlay::SiteOverlay::brand,
            ),
        );
        document::defaults(
            &view,
            &writer,
            &project,
            &target,
            &title,
            repository,
            &brand,
        )
        .await?;
        for (recorder, issues) in [
            (IssueRecorder::Definitions, defined.issues),
            (IssueRecorder::Hints, hints.issues()),
            (IssueRecorder::SiteAddress, repository.address.issues()),
        ] {
            let issues: Vec<_> = issues
                .iter()
                .map(|issue| {
                    let about = issue.declaration().unwrap_or(&target);
                    (issue.clone(), about.clone())
                })
                .collect(); // bounded: `issues`.
            SiteIssue::record(
                recorder,
                &issues,
                &dataset,
                &writer,
                project.as_str(),
            )
            .await?;
        }
        let has_code = grapharch_documentors_pages::code::available(&view).await?;
        let revisions = grapharch_collectors_repository::page_revisions::collectors(
            &dataset,
            project.as_str(),
            &inventory.names,
        )
        .await?;
        collect_all(revisions, &writer, 4).await?;
        clock.lap("collect-revisions");
        let mut pages = super::rdf_pages::rdf_pages(
            &dataset,
            &writer,
            &project,
            inventory,
            settings.map_or_else(
                grapharch_class_diagram::ClassDiagrams::local,
                overlay::SiteOverlay::class_diagrams,
            ),
            &super::data_chapter::ConfiguredSpecifications::default(),
            limits,
        )
        .await?;
        clock.lap("document-rdf-pages");
        // A file without content for a page still has the composed home page
        // and its issues.
        ensure!(
            pages.documented ||
                has_code ||
                !use_cases.is_empty() ||
                !inventory.files.is_empty(),
            "found nothing to document in {}; add a README.md or another \
             Markdown page, RDF, a data or schema file, or source code in a \
             package that GraphArch can read",
            inventory.root.display()
        );
        ComposedHome { title: &title, path: ComposedHome::PATH }
            .write(&dataset, &writer, &project)
            .await?;
        super::folder_groups::bind(&dataset, &writer, &project).await?;
        if let Some(home) = &home {
            home.bind(&dataset, &writer, &project, &profile).await?;
        }
        clock.lap("document-home");
        let images = grapharch_collectors_image::http_image_collectors(
            &dataset,
            project.as_str(),
        )
        .await?;
        collect_all(images, &writer, 4).await?;
        grapharch_collectors_diagram::fletcher::collect_requested(&dataset, &writer, project.as_str(), &inventory.root).await?;
        ProjectDocumentors::new(&dataset, &project)
            .document(ProjectDocumentor::Fletcher, &writer)
            .await?;
        clock.lap("collect-images");
        // Each ontology specification is a nested build; see `request.rs`.
        Box::pin(
            super::data_chapter::Ontologies {
                homes: pages.ontologies,
                notes: pages.notes,
            }
            .publish(
                &dataset,
                &writer,
                &project,
                super::ontology_specs::HostSite {
                    title:    &title,
                    disabled: settings
                        .map(overlay::SiteOverlay::disabled)
                        .unwrap_or_default(),
                    pdf:      settings
                        .map(overlay::SiteOverlay::pdf)
                        .unwrap_or_default(),
                    pdfs:     repository.pdfs,
                },
                defined.collected,
            ),
        )
        .await?;
        clock.lap("ontology-specifications");
        RepositoryFamilies::collect(
            &inventory.root,
            &dataset,
            &writer,
            &project,
            repository.forge,
            repository.families_checkout,
        )
        .await?;
        clock.lap("repository-families");
        crate::app::website::document(
            &dataset,
            &writer,
            project.as_str(),
            target.as_str(),
        )
        .await?;
        pages.limits.settle(&dataset, &writer, &project, &GeneratedMarkdownFiles).await?;
        clock.lap("document");
        crate::app::website::place(
            &dataset,
            &writer,
            project.as_str(),
            target.as_str(),
        )
        .await?;
        clock.lap("place");
        let revision = Assembler::new(dataset.clone())
            .assemble(project.as_str())
            .await?;
        clock.lap("assemble");
        let plan = TargetPlanner::new(dataset.clone(), revision)
            .resolve(project.as_str(), &target, &writer)
            .await?;
        clock.lap("resolve");
        Ok(plan)
    }
    .await;
    drop(writer);
    worker.await??;
    Ok((dataset, result?))
}
