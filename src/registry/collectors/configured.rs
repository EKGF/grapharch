//! Explicit source dependencies, independent of document and renderer kinds.
use {
    anyhow::{Context, Result, bail, ensure},
    git_rdf::GitRdfDependency,
    grapharch_collectors_data::{
        TabularFile,
        api::{self, ApiFile},
        data_file::DataFile,
        data_schema::SchemaFile,
    },
    grapharch_collectors_diagram as diagram,
    grapharch_collectors_markdown as markdown,
    grapharch_collectors_owl::OwlFile,
    grapharch_collectors_rdf::{
        EndpointLogins,
        RdfFile,
        RdfUrl,
        SparqlEndpointSource,
        SparqlSourceConfig,
    },
    grapharch_collectors_repository::repository_publications,
    grapharch_collectors_w3c::W3cSpecificationFile,
    grapharch_core::{
        Collector,
        CollectorUse,
        collect_all,
        collector_kind::CollectorKind,
        dataset::Dataset,
        environment_file::EnvironmentFile,
        source_discovery::exclusions::SourceExclusions,
        source_file::SourceRoot,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxrdf::{NamedNode, Term},
    std::{
        path::{Component, Path},
        sync::Arc,
    },
    tokio::{io::AsyncReadExt, sync::OnceCell},
};

mod git_rdf;

/// Most text of one configured SPARQL query.
const QUERY_BYTES: u64 = 64 * 1024;

pub async fn collect(
    root: &Path,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    concurrency: usize,
    excluded: &SourceExclusions,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let project_id = NamedNode::new(project)?;
    let uses = CollectorUse::configured(&view, &project_id).await?;
    // bounded: COLLECTOR_USES source definitions expand to at most 512
    // collector instances.
    let mut work: Vec<Arc<dyn Collector>> = Vec::new();
    let names = SourceRoot::enclosing(root).await?;
    // Read only when a source can need one.
    let logins = OnceCell::new();
    for CollectorUse { processor, kind } in &uses {
        let source = view.text(processor, "source").await?;
        if kind.reads_collected_people() {
            // Scheduled by `people::collect` after source collection.
            continue;
        }
        if *kind == CollectorKind::AuthoredUseCases {
            work.extend(
                grapharch_collectors_use_cases::authored::configured(
                    project, processor, &source, root, &view,
                )
                .await?,
            );
            ensure!(
                work.len() <= 512,
                "configured sources exceed 512 collector instances"
            );
            continue;
        }
        let collector: Arc<dyn Collector> = match kind {
            CollectorKind::AbbreviationFile => {
                Arc::new(
                    markdown::abbreviations::AbbreviationFile::configured(
                        project, processor, &source, root,
                    )
                    .await?,
                )
            },
            CollectorKind::RepositoryPublications => Arc::new(
                repository_publications::RepositoryPublications::configured(
                    project, processor, &source, &view,
                )
                .await?,
            ),
            CollectorKind::DocumentationNavigation => {
                let relative = Path::new(&source);
                ensure!(
                    relative.components().all(|part| {
                        matches!(part, Component::Normal(_) | Component::CurDir)
                    }),
                    "navigation source must be relative without traversal"
                );
                let path =
                    async_fs_io::canonicalize(root.join(relative)).await?;
                ensure!(
                    path.starts_with(root) &&
                        async_fs_io::metadata(&path).await?.is_dir(),
                    "navigation source must be a directory within project root"
                );
                let content_root =
                    grapharch_core::source_discovery::discovery::content_root(
                        root,
                        &view,
                        &project_id,
                    )
                    .await?;
                let exclusions =
                    grapharch_core::source_discovery::discovery::exclusions(
                        &content_root,
                        &view,
                        &project_id,
                    )
                    .await?
                    .and(excluded.clone());
                Arc::new(markdown::pages_navigation::PagesNavigation {
                    exclusions,
                    project: project.into(),
                    processor: processor.clone(),
                    profile: view.node(processor, "navigationProfile").await?,
                    source,
                    root: path,
                })
            },
            CollectorKind::FletcherFile => {
                Arc::new(
                    diagram::fletcher::FletcherFile::configured(
                        project, processor, &source, root, &view,
                    )
                    .await?,
                )
            },
            CollectorKind::PlantUmlFile => {
                Arc::new(
                    diagram::plantuml::PlantUmlFile::configured(
                        project, processor, &source, root, &view,
                    )
                    .await?,
                )
            },
            CollectorKind::RdfFile => {
                let path = local_source(root, &source, "RDF").await?;
                // An RDF renderer target publishes the source's exact text.
                let retain = view.is_object_of("rdfSource", processor).await?;
                Arc::new(
                    RdfFile::new(
                        project,
                        processor.as_str(),
                        names.file(path),
                    )?
                    .retaining_text(retain)
                    .as_content(),
                )
            },
            CollectorKind::OwlFile => {
                let path = local_source(root, &source, "OWL").await?;
                Arc::new(
                    OwlFile::new(
                        project,
                        processor.as_str(),
                        names.file(path),
                    )?
                    .as_content(),
                )
            },
            CollectorKind::RdfUrl => {
                Arc::new(RdfUrl::new(
                    project,
                    processor.as_str(),
                    &source,
                    &view.text(processor, "format").await?,
                )?)
            },
            CollectorKind::GitRdfFile => {
                let path = view.text(processor, "sourcePath").await?;
                let reference = view.text(processor, "gitRef").await?;
                ensure!(
                    !reference.trim().is_empty(),
                    "configured Git source requires gitRef"
                );
                ensure!(
                    !path.is_empty() &&
                        Path::new(&path).components().all(|part| {
                            matches!(part, Component::Normal(_))
                        }),
                    "configured Git sourcePath must be relative without \
                     traversal"
                );
                Arc::new(GitRdfDependency {
                    project: project.into(),
                    processor: processor.to_owned(),
                    source,
                    path: path.into(),
                    reference,
                    named_in: view.described_in(processor).await?,
                })
            },
            CollectorKind::SparqlFile => {
                let path = local_source(root, &source, "SPARQL").await?;
                Arc::new(markdown::SparqlFile::new(
                    project,
                    processor.as_str(),
                    names.file(path),
                )?)
            },
            CollectorKind::TabularFile => {
                let path = local_source(root, &source, "tabular").await?;
                let published = view
                    .optional_by(
                        processor,
                        &NamedNode::new_unchecked(
                            "http://purl.org/dc/terms/source",
                        ),
                    )
                    .await?;
                let published = match &published {
                    None => None,
                    Some(Term::NamedNode(location)) => Some(location.as_str()),
                    Some(_) => bail!("{processor} dct:source must be an IRI"),
                };
                Arc::new(TabularFile::new(
                    project,
                    processor.as_str(),
                    names.file(path),
                    published,
                )?)
            },
            CollectorKind::DataFile => {
                let path = local_source(root, &source, "data").await?;
                Arc::new(
                    DataFile::new(&project_id, root, names.file(path))?
                        .with_context(|| {
                            format!("{source} is not a supported data file")
                        })?,
                )
            },
            CollectorKind::DataSchemaFile => {
                let path = local_source(root, &source, "schema").await?;
                Arc::new(
                    SchemaFile::new(&project_id, root, names.file(path))?
                        .with_context(|| {
                            format!("{source} is not a supported data schema")
                        })?,
                )
            },
            CollectorKind::ApiFile => {
                let path = local_source(root, &source, "API").await?;
                ensure!(
                    api::supported(&path),
                    "{source} is not a supported API source"
                );
                Arc::new(ApiFile::new(&project_id, root, names.file(path))?)
            },
            CollectorKind::SparqlEndpoint => {
                let path = view.text(processor, "sourcePath").await?;
                let query =
                    query_text(&local_source(root, &path, "query").await?)
                        .await
                        .with_context(|| format!("SPARQL query {path}"))?;
                let mut endpoint = SparqlEndpointSource::new(
                    project,
                    processor.as_str(),
                    SparqlSourceConfig::public(source, query),
                )?
                .as_content();
                if dataset.network().uses_logins() {
                    let logins = logins
                        .get_or_try_init(async || {
                            EndpointLogins::read(root).await.map(Arc::new)
                        })
                        .await?;
                    endpoint = endpoint.with_logins(logins.clone());
                }
                Arc::new(endpoint)
            },
            CollectorKind::W3cPublishedSpecification => {
                let path = view.text(processor, "sourcePath").await?;
                let path = local_source(root, &path, "specification").await?;
                Arc::new(
                    W3cSpecificationFile::new(
                        project,
                        processor.as_str(),
                        names.file(path),
                        &source,
                    )?
                    .configured(),
                )
            },
            _ => bail!("unsupported configured collectorType {kind:?}"),
        };
        work.push(collector);
        ensure!(
            work.len() <= 512,
            "configured sources exceed 512 collector instances"
        );
    }
    collect_all(work, writer, concurrency).await
}

/// The text of the query file `path`, at most [`QUERY_BYTES`].
async fn query_text(path: &Path) -> Result<String> {
    let mut text = String::new(); // bounded: QUERY_BYTES + 1.
    async_fs_io::AsyncFile::open(path)
        .await?
        .take(QUERY_BYTES + 1)
        .read_to_string(&mut text)
        .await?;
    ensure!(
        text.len() as u64 <= QUERY_BYTES,
        "exceeds the {QUERY_BYTES} byte limit"
    );
    Ok(text)
}

/// A configured local source file beneath the documentation root.
async fn local_source(
    root: &Path,
    source: &str,
    kind: &str,
) -> Result<std::path::PathBuf> {
    let relative = Path::new(source);
    ensure!(
        !source.is_empty() &&
            relative
                .components()
                .all(|part| matches!(part, Component::Normal(_))),
        "configured {kind} source must be relative without traversal"
    );
    let path = async_fs_io::canonicalize(root.join(relative))
        .await
        .with_context(|| format!("configured {kind} source {source}"))?;
    ensure!(
        path.starts_with(root),
        "configured {kind} source escapes documentation root"
    );
    EnvironmentFile::refuse(&path)?;
    Ok(path)
}
