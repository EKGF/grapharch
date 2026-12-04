//! Discover a Markdown documentation tree, collect independent files in
//! parallel, and assemble a website plan. Rendering only reads that pinned KG.
pub(crate) mod discovery;
pub(crate) mod exclusions;
mod native_models;
mod pages;
pub(crate) use pages::SitePages;
mod bindings;
mod data_chapter;
mod navigation;
pub(crate) use bindings::{LICENCE_ROLE, bind};
use {
    super::{
        assembly::Assembler,
        collect::{Collector, RdfFile, collect_all},
        dataset::Dataset,
        plan::{ResolvedPlan, TargetPlanner},
        site_issue::SiteIssue,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    data_chapter::DataChapter,
    oxrdf::NamedNode,
    std::{path::Path, sync::Arc},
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
/// downloads plus CNAME.
pub async fn collect(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
) -> Result<CollectedWebsite> {
    collect_with_asset_factory(
        source,
        definitions,
        project,
        target,
        concurrency,
        &super::collect::default_http_image_factory,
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
    asset_factory: &super::collect::AssetCollectorFactory<'_>,
) -> Result<CollectedWebsite> {
    collect_with_configuration(
        source,
        definitions,
        project,
        target,
        concurrency,
        asset_factory,
        SourceConfiguration {
            collector:        Arc::new(RdfFile::new(
                project,
                "urn:grapharch:website-definitions",
                definitions.to_owned(),
            )?),
            data_root:        DataRoot::SourceTree,
            mkdocs_metadata:  false,
            repository:       None,
            extra_collectors: Vec::new(),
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

pub(crate) struct SourceConfiguration {
    pub collector:        Arc<dyn Collector>,
    pub data_root:        DataRoot,
    pub mkdocs_metadata:  bool,
    pub repository:       Option<Arc<super::collect::git::RepositoryScan>>,
    pub extra_collectors: Vec<Arc<dyn Collector>>,
}

pub(crate) async fn collect_with_configuration(
    source: &Path,
    definitions: &Path,
    project: &str,
    target: &str,
    concurrency: usize,
    asset_factory: &super::collect::AssetCollectorFactory<'_>,
    configuration: SourceConfiguration,
) -> Result<CollectedWebsite> {
    let source = tokio::fs::canonicalize(source).await?;
    let definitions = tokio::fs::canonicalize(definitions).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 16, 4 * 1024 * 1024)?;
    let result = async {
        configuration.collector.collect(&writer).await?;
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_collected_for(project).await?,
        );
        let project_id = NamedNode::new(project)?;
        let target_id = NamedNode::new(target)?;
        // bounded: one per omitted chapter value, and one title.
        let mut issues = Vec::new();
        let data = if DataChapter::shown(&view, &target_id, &mut issues).await?
        {
            Some(
                pages::SitePages {
                    source:          &source,
                    repository:      configuration.repository.as_deref(),
                    mkdocs_metadata: configuration.mkdocs_metadata,
                    skip:            Some(&definitions),
                    data:            None,
                }
                .data_sources(&view, project, configuration.data_root)
                .await?,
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
        }
        .collectors(&view, project)
        .await?;
        if let Some(data) = &data {
            pages.extend(data.collectors(&dataset, &view, &project_id).await?);
        }
        let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: 256 discovered sources and two repository records.
        ensure!(
            configuration.extra_collectors.len() <= 64,
            "website exceeds 64 explicit auxiliary collectors"
        );
        work.extend(configuration.extra_collectors);
        if let Some(repository) = &configuration.repository {
            work.push(repository.provenance.clone());
        }
        let mut repositories = Vec::new(); // bounded: source tree and definitions can name at most two enclosing clones.
        for directory in [
            source.as_path(),
            definitions
                .parent()
                .expect("canonical definitions have a parent"),
        ] {
            if let Some(scan) =
                super::collect::git::enclosing_repository(directory, project)
                    .await? &&
                !repositories.contains(&scan.root)
            {
                repositories.push(scan.root);
                work.push(scan.provenance);
            }
        }
        for path in super::source_walk::SourceWalk::new(
            &source,
            super::collect::api::supported,
        )
        .configured(&view, &project_id)
        .await?
        .files()
        .await?
        {
            work.push(Arc::new(super::collect::api::ApiFile::new(
                &project_id,
                &source,
                &path,
            )?));
        }
        work.extend(pages);
        collect_all(work, &writer, concurrency).await?;

        super::collect::configured::collect(
            &source,
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;

        super::document::plantuml::document(&dataset, project, &writer).await?;
        let ontologies = match &data {
            Some(data) => {
                Some(data.document(&dataset, &writer, &project_id).await?)
            },
            None => None,
        };
        let content = discovery::content_root(
            &source,
            &crate::publication::view::RevisionView::new(
                dataset.clone(),
                dataset.snapshot_collected_for(project).await?,
            ),
            &NamedNode::new(project)?,
        )
        .await?;
        super::collect::fletcher::collect_requested(
            &dataset, &writer, project, &content,
        )
        .await?;
        super::document::fletcher::document(&dataset, project, &writer).await?;
        super::document::use_cases::authored::document(
            &dataset, project, &writer,
        )
        .await?;
        native_models::collect(
            &source,
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;
        let images = super::collect::http_image_collectors_with_factory(
            &dataset,
            project,
            asset_factory,
        )
        .await?;
        collect_all(images, &writer, concurrency).await?;
        let revisions =
            super::repository::page_revisions::collectors(&dataset, project)
                .await?;
        collect_all(revisions, &writer, concurrency).await?;

        super::collect::people::collect(
            &dataset,
            &writer,
            project,
            concurrency,
        )
        .await?;
        super::ontology_specification::collect(
            &source,
            &dataset,
            &writer,
            project,
            &ontologies
                .as_ref()
                .map(|ontologies| ontologies.member_paths())
                .unwrap_or_default(),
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
            let disabled = super::disabled_renderers::DisabledRenderers::read(
                &view,
                &view.node(&target_id, "profile").await?,
            )
            .await?;
            ontologies
                .publish(
                    &dataset,
                    &writer,
                    &project_id,
                    super::quick_build::HostSite { title: &title, disabled },
                    &[],
                )
                .await?;
        }
        let issues = issues
            .into_iter()
            .map(|issue| (issue, target_id.clone()))
            .collect::<Vec<_>>(); // bounded: as above.
        SiteIssue::record(&issues, &dataset, &writer, project).await?;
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
                tokio::fs::canonicalize(source.join(path.value())).await?;
            super::gallery::collect(&root, &dataset, &writer, project).await?;
        }
        bind(&dataset, &writer, project, target).await?;
        let revision =
            Assembler::new(dataset.clone()).assemble(project).await?;
        TargetPlanner::new(dataset.clone(), revision)
            .resolve(project, &target_id, &writer)
            .await
    }
    .await;
    drop(writer);
    worker.await??;
    Ok(CollectedWebsite { dataset, plan: result? })
}
