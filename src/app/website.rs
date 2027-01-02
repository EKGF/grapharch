//! Discover a Markdown documentation tree, collect independent files in
//! parallel, and assemble a website plan. Rendering only reads that pinned KG.
use grapharch_core::source_discovery::discovery;
mod native_models;
mod pages;
pub(crate) use {
    home::ComposedHome,
    pages::SitePages,
    repeated_texts::report as report_repeated_texts,
};
mod absent_exclusions;
mod bindings;
mod companion_pdf;
mod custom_chapters;
mod data_chapter;
mod home;
mod left_out_pages;
mod navigation;
mod page_addresses;
mod page_room;
mod repeated_texts;
mod repository_chapter;
use {
    super::{
        gallery::GalleryMemory,
        own_ontology::OwnOntology,
        quick_build::{DataSources, ImportedHints, WEBSITE_DEFINITIONS},
        site_address::SiteAddress,
    },
    crate::registry::{
        collectors::{discovered::PythonCode, loose_code::LooseSources},
        documentors::{ProjectDocumentor, ProjectDocumentors},
    },
    absent_exclusions::AbsentExclusions,
    anyhow::{Result, ensure},
    custom_chapters::CustomChapters,
    data_chapter::DataChapter,
    grapharch_collectors_git::checkouts::{Checkouts, PinnedTree},
    grapharch_collectors_rdf::RdfFile,
    grapharch_collectors_repository::{
        ForgeAccess,
        RepositoryDiscoverer,
        RepositoryRecord,
        RustSource,
    },
    grapharch_core::{
        Collector,
        chapter::{ChapterIri, OmittedChapters},
        collect_all,
        dataset::Dataset,
        file_identity::FileIdentifier,
        network::Network,
        pdf_name::Edition,
        resolved_plan::ResolvedPlan,
        site_issue::SiteIssue,
        source_file::SourceRoot,
        source_walk::LooseCode,
        view::RevisionView,
        website_address::WebsiteAddress,
        writer::GraphWriter,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    grapharch_preview::Pdfs,
    oxrdf::NamedNode,
    std::{path::Path, sync::Arc},
};
pub(crate) use {
    bindings::{bind, document, place},
    page_addresses::PageAddresses,
};

/// A complete collected dataset and immutable website plan.
pub struct CollectedWebsite {
    /// Sources, metadata, and planning contributions.
    pub dataset: Dataset,
    /// Renderer input that remains usable after dataset export/import.
    pub plan:    ResolvedPlan,
}

/// Build a website plan from a bounded documentation tree and RDF definitions.
/// Hidden and underscore-prefixed directories are excluded from discovery.
/// Supported sources are Markdown pages, SVG/PNG/JPEG images, and `.ttl`/`.txt`
/// downloads plus CNAME. The Code and Repository chapters are read from Git,
/// package manifests and the forge API.
pub async fn collect(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
) -> Result<CollectedWebsite> {
    collect_with_access(
        source,
        definitions,
        project,
        target,
        concurrency,
        &grapharch_collectors_image::default_http_image_factory,
        WebsiteBuildOptions {
            network:           Network::online(),
            forge:             ForgeAccess::Allowed,
            families_checkout: None,
            address:           SiteAddress::Unneeded,
            max_prefixes:      None,
            pdfs:              Pdfs::Compiled,
            edition:           &Edition::Default,
            omitted:           &[],
            definitions:       Vec::new(),
            gallery:           GalleryMemory::default(),
        },
    )
    .await
}

/// Build a site with an explicit factory for retained image sources. Source
/// requests are deduplicated across the complete Markdown batch before any
/// specialized image collector runs.
pub async fn collect_with_asset_factory(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
    asset_factory: &grapharch_collectors_image::AssetCollectorFactory<'_>,
) -> Result<CollectedWebsite> {
    collect_with_access(
        source,
        definitions,
        project,
        target,
        concurrency,
        asset_factory,
        WebsiteBuildOptions {
            network:           Network::online(),
            forge:             ForgeAccess::Never,
            families_checkout: None,
            address:           SiteAddress::Unneeded,
            max_prefixes:      None,
            pdfs:              Pdfs::Compiled,
            edition:           &Edition::Default,
            omitted:           &[],
            definitions:       Vec::new(),
            gallery:           GalleryMemory::default(),
        },
    )
    .await
}

pub(crate) struct WebsiteBuildOptions<'a> {
    /// The network access of the build.
    pub network:           Network,
    pub forge:             ForgeAccess,
    /// A checkout of the root of the repository families.
    pub families_checkout: Option<&'a Path>,
    /// Its public address, unless the sources declare it.
    pub address:           SiteAddress<'a>,
    /// The command line's limit on distinct source prefix bindings.
    pub max_prefixes:
        Option<grapharch_documentor_support::prefix_limit::PrefixLimit>,
    /// Whether the PDFs of its ontology specifications are compiled now.
    pub pdfs:              Pdfs,
    /// The edition that names those PDFs.
    pub edition:           &'a Edition,
    /// Ontology specification targets left out of the website.
    pub omitted:           &'a [NamedNode],
    /// The project's definitions beside the file that declares it.
    pub definitions:       Vec<Arc<dyn Collector>>, // bounded: as its files.
    /// The showcases that a preview kept from its last build.
    pub gallery:           GalleryMemory,
}

pub(crate) async fn collect_with_access(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
    asset_factory: &grapharch_collectors_image::AssetCollectorFactory<'_>,
    options: WebsiteBuildOptions<'_>,
) -> Result<CollectedWebsite> {
    let file = SourceRoot::enclosing(source)
        .await?
        .file(async_fs_io::canonicalize(definitions).await?);
    collect_with_configuration(
        source,
        definitions,
        project,
        target,
        concurrency,
        asset_factory,
        SourceConfiguration {
            collector:         Arc::new(RdfFile::new(
                project,
                WEBSITE_DEFINITIONS,
                file,
            )?),
            data_root:         DataRoot::SourceTree,
            mkdocs_metadata:   false,
            repository:        None,
            extra_collectors:  options.definitions,
            network:           options.network,
            forge:             options.forge,
            families_checkout: options.families_checkout,
            address:           options.address,
            max_prefixes:      options.max_prefixes,
            pdfs:              options.pdfs,
            edition:           options.edition,
            omitted:           options.omitted,
            gallery:           options.gallery,
            hints:             None,
        },
    )
    .await
}

/// Where a configured website finds the files of its Data chapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataRoot {
    /// The whole source tree: a website defined by GraphArch configuration,
    /// whose ontologies may sit beside its content source.
    SourceTree,
    /// Only the content root: an imported MkDocs or mdBook configuration,
    /// whose `docs_dir` or `src` bounds what it publishes.
    ContentRoot,
}

pub(crate) struct SourceConfiguration<'a> {
    /// Its public address, unless the sources declare it.
    pub address:           SiteAddress<'a>,
    /// The command line's limit on distinct source prefix bindings.
    pub max_prefixes:
        Option<grapharch_documentor_support::prefix_limit::PrefixLimit>,
    /// Whether the PDFs of its ontology specifications are compiled now.
    pub pdfs:              Pdfs,
    /// The edition that names those PDFs.
    pub edition:           &'a Edition,
    /// Ontology specification targets left out of the website.
    pub omitted:           &'a [NamedNode],
    /// The showcases that a preview kept from its last build.
    pub gallery:           GalleryMemory,
    /// The hints that refine the website of another tool.
    pub hints:             Option<ImportedHints<'a>>,
    pub collector:         Arc<dyn Collector>,
    pub data_root:         DataRoot,
    pub mkdocs_metadata:   bool,
    pub repository: Option<Arc<grapharch_collectors_git::git::RepositoryScan>>,
    pub extra_collectors:  Vec<Arc<dyn Collector>>,
    /// The network access of the build.
    pub network:           Network,
    /// Whether the Code and Repository chapters may ask the forge API.
    pub forge:             ForgeAccess,
    /// A checkout of the root of the repository families.
    pub families_checkout: Option<&'a Path>,
}

pub(crate) async fn collect_with_configuration(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
    asset_factory: &grapharch_collectors_image::AssetCollectorFactory<'_>,
    configuration: SourceConfiguration<'_>,
) -> Result<CollectedWebsite> {
    let source = async_fs_io::canonicalize(source).await?;
    let definitions = async_fs_io::canonicalize(definitions).await?;
    let dataset =
        Dataset::memory()?.with_network(configuration.network.clone());
    let project_id = NamedNode::new(project)?;
    let files: Arc<dyn FileIdentifier> = match &configuration.repository {
        Some(pinned) => {
            Arc::new(
                PinnedTree::of(&project_id, pinned.origin(), &source).await?,
            )
        },
        None => Arc::new(Checkouts::of(&project_id, &source).await?),
    };
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 16, 4 * 1024 * 1024)?;
    let names = SourceRoot::enclosing(&source).await?;
    let writer = writer.within(names.clone()).identifying(files);
    let mut clock = grapharch_core::stage_clock::StageClock::start();
    let result = async {
        configuration.collector.collect(&writer).await?;
        if let Some(hints) = &configuration.hints {
            hints
                .state(
                    &dataset,
                    &writer,
                    &NamedNode::new(project)?,
                    &NamedNode::new(target)?,
                )
                .await?;
        }
        let excluded = configuration
            .hints
            .map(|hints| hints.exclusions())
            .unwrap_or_default();
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project).await?,
        );
        let target_id = NamedNode::new(target)?;
        // bounded: one per omitted chapter value, chapter declaration
        // problem and exclusion, and one title and address.
        let mut issues = WebsiteAddress::misplaced(&view, &target_id).await?;
        let stated =
            WebsiteAddress::read(&view, &project_id, &target_id).await?;
        let address = if issues.is_empty() {
            configuration.address
        } else {
            configuration.address.of_misplaced()
        }
        .settle(
            &source,
            &configuration.network,
            stated.canonical(),
        )
        .await;
        address.write(&writer, &project_id, &target_id).await?;
        issues.extend_from_slice(address.issues());
        let (omitted, invalid) =
            OmittedChapters::of_target(&view, &target_id).await?;
        issues.extend(
            invalid.into_iter().map(|value| {
                SiteIssue::InvalidOmittedChapter { value: value.0 }
            }),
        );
        // Another tool's configuration can exclude what it writes itself.
        if configuration.data_root == DataRoot::SourceTree {
            issues.extend(
                AbsentExclusions::issues(&source, &view, &project_id).await?,
            );
        }
        let own_ontology = OwnOntology::published_by(&view, &project_id)
            .await?
            .map(Arc::new);
        let shows_data = omitted.shows(&ChapterIri::data());
        let mut left_out = Vec::new(); // bounded: one per discovery.
        let code = configuration.data_root == DataRoot::SourceTree &&
            omitted.shows(&ChapterIri::code());
        let loose = LooseCode::read(&view, &project_id).await?;
        let python = if code {
            PythonCode::of(&source, loose.clone()).await?
        } else {
            PythonCode::Omitted
        };
        let data =
            if shows_data || code || omitted.shows(&ChapterIri::use_cases()) {
                let (sources, reports) = pages::SitePages {
                    source:          &source,
                    repository:      configuration.repository.as_deref(),
                    mkdocs_metadata: configuration.mkdocs_metadata,
                    skip:            Some(&definitions),
                    data:            None,
                    configured:      None,
                    hints:           configuration.hints,
                }
                .data_sources(
                    &view,
                    project,
                    configuration.data_root,
                    own_ontology.clone(),
                    python.clone(),
                )
                .await?;
                left_out = reports;
                Some(
                    if shows_data {
                        sources
                    } else {
                        sources.without_data()?
                    },
                )
            } else {
                None
            };
        let mut pages = pages::SitePages {
            source:          &source,
            repository:      configuration.repository.as_deref(),
            mkdocs_metadata: configuration.mkdocs_metadata,
            skip:            Some(&definitions),
            data:            data.as_ref(),
            configured:      None,
            hints:           configuration.hints,
        }
        .collectors(&view, project)
        .await?;
        if let Some(data) = &data {
            pages.extend(data.collectors(&dataset, &view, &project_id).await?);
        }
        let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: the discovery source budget and two repository records.
        ensure!(
            configuration.extra_collectors.len() <= 64,
            "website exceeds 64 explicit auxiliary collectors"
        );
        work.extend(configuration.extra_collectors);
        work.extend(
            repository_collectors(
                &source,
                &project_id,
                &omitted,
                RepositoryDiscoverer::new(
                    configuration.forge,
                    configuration.network.clone(),
                ),
            )
            .await?,
        );
        if let Some(repository) = &configuration.repository {
            work.push(repository.provenance.clone());
        }
        let mut origins = Vec::new(); // bounded: as `repositories`.
        let mut repositories = Vec::new(); // bounded: source tree and definitions can name at most two enclosing clones.
        for directory in [
            source.as_path(),
            definitions
                .parent()
                .expect("canonical definitions have a parent"),
        ] {
            if let Some(scan) =
                grapharch_collectors_git::git::enclosing_repository(
                    directory, project,
                )
                .await? &&
                !repositories.contains(&scan.root)
            {
                // Another clone of the same repository is another observation
                // of it.
                work.push(
                    if origins.contains(scan.origin()) {
                        scan.definitions_provenance()
                    } else {
                        origins.push(scan.origin().clone());
                        scan.provenance.clone()
                    },
                );
                repositories.push(scan.root);
            }
        }
        let apis = grapharch_core::source_walk::SourceWalk::new(
            &source,
            grapharch_collectors_data::api::supported,
        )
        .configured(&view, &project_id)
        .await?
        .excluding(excluded.clone())
        .select()
        .await?;
        left_out
            .extend(apis.left_out.map(|sources| sources.report(&project_id)));
        for report in left_out {
            work.push(Arc::new(report));
        }
        if code {
            work.extend(
                LooseSources {
                    project: &project_id,
                    root:    &source,
                    files:   &apis.files,
                    python:  &python,
                    rule:    &loose,
                }
                .collectors()
                .await?,
            );
        }
        for path in apis.files {
            work.push(Arc::new(
                grapharch_collectors_data::api::ApiFile::new(
                    &project_id,
                    &source,
                    names.file(path),
                )?,
            ));
        }
        work.extend(pages);
        collect_all(work, &writer, concurrency).await?;
        clock.lap("collect");

        crate::registry::collectors::configured::collect(
            &source,
            &dataset,
            &writer,
            project,
            concurrency,
            &excluded,
        )
        .await?;
        let no_files;
        let sources = match &data {
            Some(data) => data,
            None => {
                no_files = DataSources::none(&source, &definitions).await?;
                &no_files
            },
        };
        let collected = sources.collected(&dataset, &project_id).await?;
        collected.leave_out_unusable(&writer).await?;
        Box::pin(collected.require_complete_assets()).await?;
        grapharch_collectors_repository::RepositoryFamilies::collect(
            &source,
            &dataset,
            &writer,
            &project_id,
            configuration.forge,
            configuration.families_checkout,
        )
        .await?;

        let documentors = ProjectDocumentors::new(&dataset, &project_id);
        documentors
            .document(ProjectDocumentor::PlantUml, &writer)
            .await?;
        let content = discovery::content_root(
            &source,
            &grapharch_core::view::RevisionView::new(
                dataset.clone(),
                dataset.snapshot_collected_for(project).await?,
            ),
            &NamedNode::new(project)?,
        )
        .await?;
        grapharch_collectors_diagram::fletcher::collect_requested(
            &dataset, &writer, project, &content,
        )
        .await?;
        documentors
            .document(ProjectDocumentor::Fletcher, &writer)
            .await?;
        documentors
            .document(ProjectDocumentor::AuthoredUseCases, &writer)
            .await?;
        native_models::collect(
            &source,
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;
        let revisions =
            grapharch_collectors_repository::page_revisions::collectors(
                &dataset, project, &names,
            )
            .await?;
        collect_all(revisions, &writer, concurrency).await?;
        clock.lap("collect-revisions");
        let (ontologies, mut rdf_pages) = match &data {
            Some(data) => {
                let (ontologies, limits) = data
                    .document(
                        &dataset,
                        &writer,
                        &project_id,
                        configuration.max_prefixes,
                    )
                    .await?;
                (Some(ontologies), Some(limits))
            },
            None => (None, None),
        };
        clock.lap("document-rdf-pages");
        let images =
            grapharch_collectors_image::http_image_collectors_with_factory(
                &dataset,
                project,
                asset_factory,
            )
            .await?;
        collect_all(images, &writer, concurrency).await?;
        clock.lap("collect-images");

        grapharch_collectors_people::person::collect(
            &dataset,
            &writer,
            project,
            &repositories,
            concurrency,
        )
        .await?;
        super::ontology_specification::collect(
            super::ontology_specification::SpecificationSources {
                root:     &source,
                members:  ontologies
                    .as_ref()
                    .map(|ontologies| ontologies.member_paths())
                    .unwrap_or_default(),
                ontology: own_ontology.as_deref(),
            },
            &dataset,
            &writer,
            project,
            configuration.pdfs,
            configuration.edition,
            configuration.omitted,
        )
        .await?;
        // Only generated specifications name the site as their publisher.
        if let Some(ontologies) = ontologies.as_ref().filter(|o| !o.is_empty())
        {
            let view = RevisionView::new(
                dataset.clone(),
                dataset.snapshot_for(project).await?,
            );
            let title = if !ontologies.generates() {
                String::new()
            } else {
                DataChapter::site_title(
                    &view,
                    &project_id,
                    &target_id,
                    &mut issues,
                )
                .await?
            };
            // The website's profile turns off the same renderers for the
            // specifications generated beneath it.
            let disabled =
                grapharch_core::disabled_renderers::DisabledRenderers::read(
                    &view,
                    &view.node(&target_id, "profile").await?,
                )
                .await?;
            ontologies
                .publish(
                    &dataset,
                    &writer,
                    &project_id,
                    super::quick_build::HostSite {
                        title: &title,
                        disabled,
                        pdf: super::quick_build::PdfPolicy::default(),
                        pdfs: configuration.pdfs,
                    },
                    &[],
                )
                .await?;
        }
        clock.lap("ontology-specifications");
        CustomChapters::bind(&dataset, &writer, &project_id, &mut issues)
            .await?;
        let issues = issues
            .into_iter()
            .map(|issue| {
                let reference =
                    issue.declaration().unwrap_or(&target_id).clone();
                (issue, reference)
            })
            .collect::<Vec<_>>(); // bounded: as above.
        SiteIssue::record(
            grapharch_core::site_issue::IssueRecorder::Website,
            &issues,
            &dataset,
            &writer,
            project,
        )
        .await?;
        let source_view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project).await?,
        );
        if let Some(value) = source_view
            .optional(&NamedNode::new(project)?, "showcasesSource")
            .await?
        {
            let oxrdf::Term::Literal(path) = value else {
                anyhow::bail!(
                    "showcasesSource must be a directory path literal"
                )
            };
            let root =
                async_fs_io::canonicalize(source.join(path.value())).await?;
            super::gallery::collect(
                &root,
                &dataset,
                &writer,
                project,
                &configuration.gallery,
            )
            .await?;
        }
        document(&dataset, &writer, project, target).await?;
        if let Some(pages) = &mut rdf_pages {
            pages
                .settle(
                    &dataset,
                    &writer,
                    &project_id,
                    &grapharch_collectors_markdown::GeneratedMarkdownFiles,
                )
                .await?;
        }
        clock.lap("document");
        place(&dataset, &writer, project, target).await?;
        clock.lap("place");
        let revision =
            Assembler::new(dataset.clone()).assemble(project).await?;
        clock.lap("assemble");
        let plan = TargetPlanner::new(dataset.clone(), revision)
            .resolve(project, &target_id, &writer)
            .await?;
        clock.lap("resolve");
        Ok(plan)
    }
    .await;
    drop(writer);
    worker.await??;
    Ok(CollectedWebsite { dataset, plan: result? })
}

/// The collectors of the Code and Repository chapters, as a
/// zero-configuration build has them: the Rust sources and the repository
/// facts of the repository enclosing `source`. A chapter the profile omits
/// is not collected; the repository facts are kept for Code's deliverables
/// when only Repository is omitted, and the website then shows no
/// Repository chapter.
async fn repository_collectors(
    source: &Path,
    project: &NamedNode,
    omitted: &OmittedChapters,
    discoverer: RepositoryDiscoverer,
) -> Result<Vec<Arc<dyn Collector>>> {
    let code = omitted.shows(&ChapterIri::code());
    let repository = omitted.shows(&ChapterIri::repository());
    let mut collectors: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: two.
    if !code && !repository {
        return Ok(collectors);
    }
    let facts = discoverer.discover(source).await;
    // Content outside any Git repository and without a package manifest
    // documents no repository.
    if facts.git.is_none() && !facts.has_package() {
        return Ok(collectors);
    }
    let root = facts
        .git
        .as_ref()
        .map_or_else(|| source.to_owned(), |git| git.root.clone());
    anyhow::ensure!(root.is_absolute(), "invalid repository path");
    // Named by the project, not the checkout's location, so a build in
    // another directory is the same publication.
    let origin = format!("{}#repository", project.as_str());
    if code &&
        let Some(rust) =
            RustSource::new(project.clone(), &root, origin.clone(), &facts)
    {
        collectors.push(Arc::new(rust));
    }
    collectors.push(Arc::new(RepositoryRecord::new(
        project.clone(),
        origin,
        facts,
    )));
    Ok(collectors)
}
