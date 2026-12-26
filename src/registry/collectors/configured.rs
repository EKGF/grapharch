//! Explicit source dependencies, independent of document and renderer kinds.
use {
    anyhow::{Context, Result, bail, ensure},
    async_trait::async_trait,
    grapharch_collectors_diagram as diagram,
    grapharch_collectors_git::git,
    grapharch_collectors_markdown as markdown,
    grapharch_collectors_owl::OwlFile,
    grapharch_collectors_rdf::{RdfFile, RdfUrl, unavailable::Unavailable},
    grapharch_collectors_repository::repository_publications,
    grapharch_core::{
        Collector,
        SourceIdentity,
        collect_all,
        collector_kind::CollectorKind,
        dataset::Dataset,
        diagnostic_graph::Observer,
        network::NetworkError,
        source_file::SourceRoot,
        view::RevisionView,
        writer::{ContributionStream, GraphWriter},
    },
    oxrdf::{NamedNode, Term},
    std::{
        path::{Component, Path, PathBuf},
        sync::Arc,
    },
};

pub async fn collect(
    root: &Path,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    concurrency: usize,
) -> Result<()> {
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let mut definitions =
        view.objects(&NamedNode::new(project)?, "collector").await?;
    // bounded: 32 explicit source definitions expand to at most 512 collector
    // instances.
    let mut work: Vec<Arc<dyn Collector>> = Vec::new();
    let names = SourceRoot::enclosing(root).await?;
    let mut count = 0;
    while let Some(row) = definitions.next().await? {
        count += 1;
        ensure!(
            count <= 32,
            "configured sources exceed 32-source budget"
        );
        let Term::NamedNode(processor) = &row["value"] else {
            bail!("configured collector must be an IRI")
        };
        ensure!(
            view.has_type(processor, "CollectorUse").await?,
            "configured source must be typed CollectorUse"
        );
        let kind = CollectorKind::from_node(
            &view.node(processor, "collectorType").await?,
        )?;
        let source = view.text(processor, "source").await?;
        if kind.reads_collected_people() {
            // Scheduled by `people::collect` after source collection.
            continue;
        }
        if kind == CollectorKind::AuthoredUseCases {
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
                let project_id = NamedNode::new(project)?;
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
                    .await?;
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
                })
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

struct GitRdfDependency {
    project:   String,
    processor: NamedNode,
    source:    String,
    path:      PathBuf,
    reference: String,
}

#[async_trait]
impl Collector for GitRdfDependency {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: self.processor.as_str(),
            source:    &self.source,
        })
    }

    fn role(&self) -> grapharch_core::SourceRole {
        grapharch_core::SourceRole::Definition
    }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        let scanned = git::remote_repository(
            output.network(),
            &self.source,
            &self.reference,
            Path::new("output/cache/git"),
            &self.project,
        )
        .await;
        let repository = match scanned {
            Ok(repository) => repository,
            Err(error) => {
                let Some(NetworkError::Offline(url)) = NetworkError::of(&error)
                else {
                    return Err(error);
                };
                let observer = Observer {
                    project:   &self.project,
                    processor: self.processor.as_str(),
                    source:    &self.source,
                };
                Unavailable::report(&observer, url, &error, output).await?;
                return Ok("git-rdf-unavailable".into());
            },
        };
        repository.provenance.produce(output).await?;
        repository
            .blob(&self.path)
            .await?
            .rdf_collector(self.processor.as_str(), false)?
            .produce(output)
            .await
    }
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
    Ok(path)
}
