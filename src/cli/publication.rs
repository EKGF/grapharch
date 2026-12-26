//! Independently invocable operations for the graph-backed publication
//! pipeline.

use {
    crate::registry::renderers::{PublishOutcome, Publisher},
    anyhow::{Context, Result, ensure},
    clap::{Args, Subcommand, ValueEnum},
    grapharch_collectors_data::TabularFile,
    grapharch_collectors_markdown::{MarkdownFile, SparqlFile},
    grapharch_collectors_rdf::RdfFile,
    grapharch_collectors_w3c::W3cSpecificationFile,
    grapharch_core::{
        Collector,
        dataset::Dataset,
        declared_terms::Vocabulary,
        pdf_name::Edition,
        rdf_codec::{RdfDocument, RdfSyntax},
        resolved_plan::ResolvedPlan,
        source_file::SourceFile,
        stage_clock::StageClock,
        validation::validate,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_planner::{
        assembly::Assembler,
        plan::TargetPlanner,
        scope::ScopeResolver,
    },
    oxigraph::store::Store,
    oxrdf::{NamedNode, Term},
    std::path::{Path, PathBuf},
    tokio::io::AsyncReadExt,
};

/// Exactly one store location is selected for every independent pipeline stage.
#[derive(Args)]
pub struct StoreOptions {
    #[arg(
        long,
        required_unless_present = "sparql_store",
        conflicts_with = "sparql_store"
    )]
    store:        Option<PathBuf>,
    /// YAML configuration for a transaction-capable external SPARQL KG.
    #[arg(long)]
    sparql_store: Option<PathBuf>,
}
impl StoreOptions {
    async fn open(&self) -> Result<Dataset> {
        if let Some(path) = &self.sparql_store {
            let bytes = bounded_file(path, 64 * 1024).await?;
            Dataset::sparql(grapharch_core::yaml::from_slice(&bytes)?).await
        } else {
            Dataset::open(
                self.store
                    .clone()
                    .ok_or_else(|| anyhow::anyhow!("a store is required"))?,
            )
            .await
        }
    }
}

#[derive(Args)]
pub struct BuildStoreOptions {
    #[arg(long, conflicts_with = "sparql_store")]
    store:        Option<PathBuf>,
    #[arg(long)]
    sparql_store: Option<PathBuf>,
}
impl BuildStoreOptions {
    async fn open(&self) -> Result<Dataset> {
        match (&self.store, &self.sparql_store) {
            (Some(path), None) => Dataset::open(path.clone()).await,
            (None, Some(path)) => {
                Dataset::sparql(grapharch_core::yaml::from_slice(
                    &bounded_file(path, 64 * 1024).await?,
                )?)
                .await
            },
            (None, None) => Dataset::memory(),
            _ => anyhow::bail!("choose one KG backend"),
        }
    }
}

mod args;
pub use args::{BuildFamilyArgs, BuildSiteArgs, ReasonArgs};

/// Independently executable publication operations using a persistent shared
/// dataset.
#[derive(Subcommand)]
pub enum PublicationCommand {
    /// Build selected targets from definitions at an exact controlling commit
    /// and content at an exact designated commit.
    BuildRevision {
        /// Emit the build record as one JSON object on stdout.
        #[arg(long)]
        json:    bool,
        #[command(flatten)]
        request: Box<crate::app::revision_build::BuildRequest>,
    },
    /// Regenerate the known-vocabulary registry's canonical hashes and term
    /// digests from the official distributions it lists. A maintainer tool:
    /// it needs the network, and no build runs it.
    #[command(hide = true)]
    RefreshKnownVocabularies {
        /// The hand-maintained `known-vocabularies.ttl`.
        #[arg(long)]
        registry: PathBuf,
        /// The generated `known-vocabulary-digests.ttl` to write.
        #[arg(long)]
        output:   PathBuf,
    },
    /// Pin a worker executable in an isolated process without opening a KG.
    #[command(hide = true)]
    PrepareBookWorker {
        #[arg(long)]
        root:            PathBuf,
        #[arg(long)]
        expected_engine: Option<String>,
        #[arg(long)]
        watch_parent:    bool,
    },
    /// Compile one immutable book job without opening a KG.
    #[command(hide = true)]
    CompileBook {
        #[arg(long)]
        root:            PathBuf,
        #[arg(long)]
        main:            String,
        #[arg(long)]
        expected_engine: Option<String>,
        #[arg(long)]
        watch_parent:    bool,
    },
    /// Assemble static website/specification artifacts for deployment.
    PackageSite {
        #[arg(long)]
        config:      PathBuf,
        #[arg(long)]
        output_root: PathBuf,
        #[arg(long)]
        mount:       Option<String>,
    },
    /// Collect a documentation tree and publish its logical topics as a
    /// website.
    BuildSite(BuildSiteArgs),
    /// Run every declared showcase, retain reports and KGs, and fail if any
    /// case fails.
    VerifyGallery {
        #[arg(long)]
        json:        bool,
        #[command(flatten)]
        backend:     BuildStoreOptions,
        #[arg(long)]
        source:      PathBuf,
        #[arg(long)]
        project:     String,
        #[arg(long)]
        output_root: PathBuf,
    },
    /// Collect an explicitly registered family of RDF ontologies and publish
    /// its reference.
    BuildFamily(BuildFamilyArgs),
    /// Render a pinned target plan without rereading its original sources.
    Render {
        #[command(flatten)]
        store:       StoreOptions,
        #[arg(long)]
        plan:        String,
        #[arg(long)]
        snapshot:    String,
        #[arg(long)]
        output_root: PathBuf,
        /// Edition of this build: `default` for the declared default branch,
        /// otherwise the branch slug, `pr-<number>` or release version.
        /// Required whenever the target renders a PDF.
        #[arg(long, value_parser = edition)]
        edition:     Option<Edition>,
    },
    /// Assemble and atomically promote a validated project revision.
    Assemble {
        #[command(flatten)]
        store:   StoreOptions,
        #[arg(long)]
        project: String,
    },
    /// Resolve one target or every registered target from a validated revision.
    Plan {
        #[command(flatten)]
        store:    StoreOptions,
        #[arg(long)]
        project:  String,
        #[arg(long)]
        revision: String,
        #[arg(long, required_unless_present = "all", conflicts_with = "all")]
        target:   Option<String>,
        #[arg(long)]
        all:      bool,
    },
    /// Validate a bounded standalone Turtle definition document.
    Validate {
        #[arg(long)]
        definitions: PathBuf,
    },
    /// Collect one source through a bounded writer into the selected KG.
    Collect {
        #[command(flatten)]
        store:      StoreOptions,
        #[arg(long)]
        project:    String,
        #[arg(long)]
        collector:  String,
        #[arg(long, value_enum)]
        kind:       SourceKind,
        #[arg(long)]
        source:     PathBuf,
        /// Original location IRI, required for w3c-specification and optional
        /// for tabular.
        #[arg(long)]
        source_url: Option<String>,
    },
    /// Run the exact RDFS subclass profile over one explicit logical graph.
    Reason(ReasonArgs),
    /// Pin current complete source contributions without copying their
    /// assertions.
    Snapshot {
        #[command(flatten)]
        store: StoreOptions,
    },
    /// Resolve a scope against an explicit pinned snapshot.
    ResolveScope {
        #[command(flatten)]
        store:    StoreOptions,
        #[arg(long)]
        project:  String,
        #[arg(long)]
        snapshot: String,
        #[arg(long)]
        scope:    String,
    },
    /// Serve read-only inspection tools over stdio for a retained snapshot.
    Mcp {
        /// Path to an existing local publication store.
        #[arg(long)]
        store:    PathBuf,
        /// Snapshot IRI returned by publication snapshot.
        #[arg(long)]
        snapshot: String,
    },
    /// Stream an explicit inspection SELECT query from a UTF-8 query file.
    Query {
        #[command(flatten)]
        store: StoreOptions,
        #[arg(long)]
        query: PathBuf,
    },
    /// Export a complete dataset, including contributions and pinned snapshots.
    Export {
        #[command(flatten)]
        store:  StoreOptions,
        #[arg(long)]
        output: PathBuf,
    },
    /// Import into an empty dataset; existing data is never merged implicitly.
    Import {
        #[command(flatten)]
        store: StoreOptions,
        #[arg(long)]
        input: PathBuf,
    },
}

/// Supported narrowly specialized source adapters.
#[derive(Clone, Copy, ValueEnum)]
pub enum SourceKind {
    Markdown,
    Sparql,
    Rdf,
    Owl,
    SparqlEndpoint,
    Tabular,
    W3cSpecification,
}

/// Dispatch one operation. No source access is required for
/// snapshot/query/resolve/export.
pub async fn run(
    command: &PublicationCommand,
    policy: grapharch_core::build_policy::BuildPolicy,
) -> Result<()> {
    match command {
        PublicationCommand::RefreshKnownVocabularies { registry, output } => {
            grapharch_core::vendored::refresh(registry, output).await?
        },
        PublicationCommand::PrepareBookWorker {
            root,
            expected_engine,
            watch_parent,
        } => {
            if let Some(expected) = expected_engine {
                ensure!(
                    crate::registry::renderers::book_compiler_fingerprint() ==
                        *expected,
                    "book worker compiler fingerprint mismatch"
                );
            }
            if *watch_parent {
                let mut parent_input = tokio::io::stdin();
                tokio::select! {
                    result=crate::registry::renderers::prepare_book_worker(root)=>{result?;std::process::exit(0);},
                    _=parent_input.read_u8()=>{anyhow::bail!("book coordinator disconnected");}
                }
            } else {
                crate::registry::renderers::prepare_book_worker(root).await?;
            }
        },
        PublicationCommand::CompileBook {
            root,
            main,
            expected_engine,
            watch_parent,
        } => {
            if let Some(expected) = expected_engine {
                ensure!(
                    crate::registry::renderers::book_compiler_fingerprint() ==
                        *expected,
                    "book worker compiler fingerprint mismatch"
                );
            }
            if *watch_parent {
                let mut parent_input = tokio::io::stdin();
                tokio::select! {
                    result=crate::registry::renderers::compile_book(root,main)=>{result?;std::process::exit(0);},
                    _=parent_input.read_u8()=>{anyhow::bail!("book coordinator disconnected");}
                }
            } else {
                crate::registry::renderers::compile_book(root, main).await?;
            }
        },
        PublicationCommand::PackageSite { config, output_root, mount } => {
            let package = crate::app::hosting::package(
                config,
                output_root,
                mount.as_deref(),
            )
            .await?;
            println!("{}", package.display());
        },
        PublicationCommand::BuildRevision { json, request } => {
            let manifest = request.build().await?;
            if *json {
                println!("{}", serde_json::to_string(&manifest)?);
            } else {
                println!("{}", request.output_root.display());
            }
        },
        PublicationCommand::VerifyGallery {
            json,
            backend,
            source,
            project,
            output_root,
        } => {
            let report = crate::app::showcases::verify_gallery(
                backend.open().await?,
                source,
                project,
                output_root,
            )
            .await?;
            if *json {
                println!("{}", serde_json::to_string(&report)?);
            } else {
                for case in &report.cases {
                    println!(
                        "{}: {}",
                        case.id,
                        if case.succeeded { "passed" } else { "failed" }
                    );
                }
                println!(
                    "report={}",
                    output_root.join("report.json").display()
                );
            }
            report.ensure_success()?;
        },
        PublicationCommand::BuildFamily(BuildFamilyArgs {
            json,
            backend,
            sparql_sources,
            source,
            local_repository,
            github,
            git_repository,
            git_ref,
            git_cache,
            explicit,
            output_root,
            concurrency,
            edition,
        }) => {
            let ExplicitDefinitions { definitions, project, target } =
                explicit.as_ref();
            ensure!(*concurrency > 0, "concurrency must be positive");
            let mut clock = StageClock::start();
            let dataset = backend.open().await?;
            let built = if let Some(path) = sparql_sources {
                ensure!(
                    git_ref.is_none() && git_cache.is_none(),
                    "Git options require a Git source"
                );
                let configs = grapharch_core::yaml::from_slice::<
                    Vec<crate::app::ontology_family::SparqlFamilyCollector>,
                >(
                    &bounded_file(path, 256 * 1024).await?
                )?;
                collect_configured_family(
                    dataset,
                    crate::app::ontology_family::FamilySource::Sparql(&configs),
                    definitions.as_deref(),
                    project.as_deref(),
                    target.as_deref(),
                    *concurrency,
                )
                .await?
            } else if let Some(source) = source {
                ensure!(
                    git_ref.is_none() && git_cache.is_none(),
                    "Git options require a remote repository"
                );
                collect_configured_family(
                    dataset,
                    crate::app::ontology_family::FamilySource::Directory(
                        source,
                    ),
                    definitions.as_deref(),
                    project.as_deref(),
                    target.as_deref(),
                    *concurrency,
                )
                .await?
            } else if let Some(source) = local_repository {
                ensure!(
                    git_ref.is_none() && git_cache.is_none(),
                    "working-tree mode does not accept remote Git options"
                );
                collect_configured_family(
                    dataset,
                    crate::app::ontology_family::FamilySource::LocalRepository(
                        source,
                    ),
                    definitions.as_deref(),
                    project.as_deref(),
                    target.as_deref(),
                    *concurrency,
                )
                .await?
            } else {
                let url = if let Some(repository) = github {
                    let parts: Vec<_> = repository.split('/').collect();
                    ensure!(
                        parts.len() == 2 &&
                            parts.iter().all(|p| {
                                !p.is_empty() &&
                                    p.chars().all(|c| {
                                        c.is_ascii_alphanumeric() ||
                                            matches!(c, '-' | '_' | '.')
                                    })
                            }) &&
                            parts.iter().all(|p| !matches!(*p, "." | "..")),
                        "GitHub repository must be OWNER/REPO"
                    );
                    format!("https://github.com/{repository}.git")
                } else {
                    git_repository
                        .as_ref()
                        .ok_or_else(|| {
                            anyhow::anyhow!("repository source required")
                        })?
                        .clone()
                };
                let reference = git_ref.as_deref().unwrap_or("HEAD");
                let cache = git_cache.clone().unwrap_or_else(|| {
                    std::env::temp_dir().join("grapharch-git-cache")
                });
                collect_configured_family(
                    dataset,
                    crate::app::ontology_family::FamilySource::RemoteRepository {
                        url: &url,
                        reference,
                        cache: &cache,
                    },
                    definitions.as_deref(),
                    project.as_deref(),
                    target.as_deref(),
                    *concurrency,
                )
                .await?
            };
            clock.lap("plan");
            let outcome = Publisher::new(built.dataset.clone())
                .with_book_workers(std::env::current_exe()?, 2)?
                .with_policy(policy)
                .with_edition_input(edition.clone())
                .render(&built.plan, output_root)
                .await?;
            let PublishOutcome::Published(publication) = outcome else {
                anyhow::bail!("family publication was superseded")
            };
            clock.lap("render");
            built
                .dataset
                .export(output_root.join("documentation.nq"))
                .await?;
            crate::app::graph_placement::GraphPlacement::retain_declared(
                &built.dataset,
                &publication,
                &output_root.join("documentation.nq"),
            )
            .await?;
            clock.lap("export");
            if *json {
                print_build_json(
                    &publication,
                    output_root,
                    &built.plan,
                    Some((built.ontology_count, built.term_count)),
                )
                .await?;
            } else {
                println!(
                    "{}\nontologies={}\nresources={}\nplan={}\nsnapshot={}",
                    publication.directory.display(),
                    built.ontology_count,
                    built.term_count,
                    built.plan.id,
                    built.plan.snapshot
                );
            }
            publication.conclude()?;
        },
        PublicationCommand::BuildSite(BuildSiteArgs {
            json,
            source,
            definitions,
            project,
            target,
            output_root,
            concurrency,
            edition,
            offline,
        }) => {
            let mut clock = StageClock::start();
            let built = crate::app::website::collect_from_forge(
                source,
                definitions,
                project,
                target,
                *concurrency,
                *offline,
            )
            .await?;
            clock.lap("plan");
            let outcome = Publisher::new(built.dataset.clone())
                .with_book_workers(std::env::current_exe()?, 2)?
                .with_policy(policy)
                .with_edition_input(edition.clone())
                .render(&built.plan, output_root)
                .await?;
            let PublishOutcome::Published(publication) = outcome else {
                anyhow::bail!("website publication superseded")
            };
            clock.lap("render");
            built
                .dataset
                .export(output_root.join("documentation.nq"))
                .await?;
            crate::app::graph_placement::GraphPlacement::retain_declared(
                &built.dataset,
                &publication,
                &output_root.join("documentation.nq"),
            )
            .await?;
            clock.lap("export");
            if *json {
                print_build_json(&publication, output_root, &built.plan, None)
                    .await?;
            } else {
                println!("{}", publication.directory.display());
                println!(
                    "plan={}\nsnapshot={}",
                    built.plan.id, built.plan.snapshot
                );
            }
            publication.conclude()?;
        },
        PublicationCommand::Render {
            store,
            plan,
            snapshot,
            output_root,
            edition,
        } => {
            let dataset = store.open().await?;
            let plan = ResolvedPlan {
                id:       NamedNode::new(plan)?,
                snapshot: NamedNode::new(snapshot)?,
            };
            match Publisher::new(dataset)
                .with_book_workers(std::env::current_exe()?, 2)?
                .with_policy(policy)
                .with_edition_input(edition.clone())
                .render(&plan, output_root)
                .await?
            {
                PublishOutcome::Published(publication) => {
                    println!("{}", publication.directory.display());
                    publication.conclude()?;
                },
                PublishOutcome::Superseded => println!("superseded"),
            }
        },
        PublicationCommand::Assemble { store, project } => {
            let dataset = store.open().await?;
            println!(
                "{}",
                Assembler::new(dataset).assemble(project).await?.as_str()
            );
        },
        PublicationCommand::Plan {
            store,
            project,
            revision,
            target,
            all: _,
        } => {
            let dataset = store.open().await?;
            let revision = NamedNode::new(revision)?;
            Assembler::new(dataset.clone())
                .require_validated(project, &revision)
                .await?;
            let planner = TargetPlanner::new(dataset.clone(), revision.clone());
            let (writer, task) =
                GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
            let result = async {
                if let Some(target) = target {
                    let plan = planner
                        .resolve(project, &NamedNode::new(target)?, &writer)
                        .await?;
                    println!(
                        "plan={}\nsnapshot={}",
                        plan.id.as_str(),
                        plan.snapshot.as_str()
                    );
                } else {
                    let view = RevisionView::new(dataset, revision);
                    let mut targets = view
                        .objects(&NamedNode::new(project)?, "target")
                        .await?;
                    while let Some(row) = targets.next().await? {
                        let Term::NamedNode(target) = &row["value"] else {
                            anyhow::bail!("target must be an IRI")
                        };
                        let plan =
                            planner.resolve(project, target, &writer).await?;
                        println!(
                            "plan={}\nsnapshot={}",
                            plan.id.as_str(),
                            plan.snapshot.as_str()
                        );
                    }
                }
                anyhow::Ok(())
            }
            .await;
            drop(writer);
            task.await??;
            result?;
        },
        PublicationCommand::Validate { definitions } => {
            let bytes = bounded_file(definitions, 256 * 1024).await?;
            let source = definitions.display().to_string();
            let store = Store::new()?;
            // bounded: standalone definitions are capped at 256 KiB, not a
            // corpus.
            RdfDocument::new(
                &bytes,
                RdfSyntax::Turtle,
                "urn:grapharch:definitions",
            )
            .load(&store)
            .await?;
            Vocabulary::shipped()
                .await?
                .require_store(&store, &source)?;
            grapharch_core::catalogue::load(&store).await?;
            validate(&store)?;
            println!("Definitions valid");
        },
        PublicationCommand::Collect {
            store,
            project,
            collector,
            kind,
            source,
            source_url,
        } => {
            ensure!(
                match kind {
                    SourceKind::W3cSpecification => source_url.is_some(),
                    SourceKind::Tabular => true,
                    _ => source_url.is_none(),
                },
                "--source-url is required for w3c-specification and optional \
                 for tabular"
            );
            let dataset = store.open().await?;
            let (writer, task) =
                GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
            let file = SourceFile::in_repository(source).await?;
            let result = match kind {
                SourceKind::W3cSpecification => {
                    W3cSpecificationFile::new(
                        project,
                        collector,
                        file.clone(),
                        source_url.as_deref().ok_or_else(|| {
                            anyhow::anyhow!("missing --source-url")
                        })?,
                    )?
                    .collect(&writer)
                    .await
                },
                SourceKind::Markdown => {
                    async {
                        MarkdownFile::new(project, collector, file.clone())?
                            .collect(&writer)
                            .await?;
                        let images =
                            grapharch_collectors_image::http_image_collectors(
                                &dataset, project,
                            )
                            .await?;
                        grapharch_core::collect_all(images, &writer, 8).await
                    }
                    .await
                },
                SourceKind::Sparql => {
                    SparqlFile::new(project, collector, file.clone())?
                        .collect(&writer)
                        .await
                },
                SourceKind::SparqlEndpoint => {
                    let config = grapharch_core::yaml::from_slice(
                        &bounded_file(source, 128 * 1024).await?,
                    )?;
                    grapharch_collectors_rdf::SparqlEndpointSource::new(
                        project, collector, config,
                    )?
                    .collect(&writer)
                    .await
                },
                SourceKind::Rdf => {
                    RdfFile::new(project, collector, file.clone())?
                        .collect(&writer)
                        .await
                },
                SourceKind::Owl => {
                    grapharch_collectors_owl::OwlFile::new(
                        project,
                        collector,
                        file.clone(),
                    )?
                    .collect(&writer)
                    .await
                },
                SourceKind::Tabular => {
                    TabularFile::new(
                        project,
                        collector,
                        file.clone(),
                        source_url.as_deref(),
                    )?
                    .collect(&writer)
                    .await
                },
            };
            drop(writer);
            task.await??;
            result?;
        },
        PublicationCommand::Reason(ReasonArgs {
            store,
            project,
            profile,
            graph,
            default_graph,
            rounds,
            inferred,
            matches,
            scratch_bytes,
        }) => {
            ensure!(
                profile == "rdfs-subclass",
                "unsupported reasoning profile: {profile}"
            );
            let graph = match (graph, default_graph) {
                (Some(iri), false) => {
                    oxrdf::GraphName::NamedNode(NamedNode::new(iri)?)
                },
                (None, true) => oxrdf::GraphName::DefaultGraph,
                _ => {
                    anyhow::bail!(
                        "select exactly one named graph or the default graph"
                    )
                },
            };
            let dataset = store.open().await?;
            let cancellation = tokio_util::sync::CancellationToken::new();
            let mut run = Box::pin(dataset.reason_subclasses(
                project,
                grapharch_core::dataset::reasoning::ReasoningConfig::new(
                    graph,
                    inference_engine::reasoning::RunLimits::new(
                        *rounds, *inferred, *matches,
                    ),
                    *scratch_bytes,
                ),
                cancellation.clone(),
            ));
            let report = tokio::select! {
                result = &mut run => result?,
                signal = tokio::signal::ctrl_c() => {
                    cancellation.cancel();
                    let result = run.await;
                    signal?;
                    result?
                },
            };
            println!("{}", serde_json::to_string(&report)?);
        },
        PublicationCommand::Snapshot { store } => {
            let dataset = store.open().await?;
            println!("{}", dataset.snapshot().await?.as_str());
        },
        PublicationCommand::ResolveScope {
            store,
            project,
            snapshot,
            scope,
        } => {
            let dataset = store.open().await?;
            dataset.ensure_ready(project).await?;
            let resolver =
                ScopeResolver::new(dataset.clone(), NamedNode::new(snapshot)?);
            let (writer, task) =
                GraphWriter::spawn(dataset, 8, 4 * 1024 * 1024)?;
            let result = resolver
                .resolve(project, &NamedNode::new(scope)?, &writer)
                .await;
            drop(writer);
            task.await??;
            println!("{}", result?.id.as_str());
        },
        PublicationCommand::Mcp { store, snapshot } => {
            crate::app::mcp::serve(store.clone(), snapshot).await?;
        },
        PublicationCommand::Query { store, query } => {
            let query =
                String::from_utf8(bounded_file(query, 64 * 1024).await?)?;
            let dataset = store.open().await?;
            let mut rows = dataset.select(query).await?;
            while let Some(row) = rows.next().await? {
                for (variable, value) in row.iter() {
                    print!("{variable}={value}\t");
                }
                println!();
            }
        },
        PublicationCommand::Export { store, output } => {
            store.open().await?.export(output.clone()).await?
        },
        PublicationCommand::Import { store, input } => {
            store.open().await?.import(input.clone()).await?
        },
    }
    Ok(())
}

async fn bounded_file(path: &PathBuf, limit: u64) -> Result<Vec<u8>> {
    let limit = usize::try_from(limit)
        .context("operation byte limit exceeds platform size")?;
    async_fs_io::read_bounded(path, limit)
        .await
        .with_context(|| {
            format!(
                "reading {} within operation byte limit",
                path.display()
            )
        })
}

/// Versioned result for CI consumers. Paths come from the completed
/// publication, rather than assumptions about renderer destination layout.
async fn print_build_json(
    publication: &crate::registry::renderers::Publication,
    output_root: &std::path::Path,
    plan: &ResolvedPlan,
    counts: Option<(usize, usize)>,
) -> Result<()> {
    let directory = &publication.directory;
    let publication_path = async_fs_io::canonicalize(directory).await?;
    let pdf_path = match &publication.manifest.pdf {
        Some(name) => {
            Some(async_fs_io::canonicalize(directory.join(name)).await?)
        },
        None => None,
    };
    let kg_path =
        async_fs_io::canonicalize(output_root.join("documentation.nq")).await?;
    let mut result = serde_json::json!({
        "schema_version": 1,
        "publication_path": publication_path,
        "pdf_path": pdf_path,
        "kg_path": kg_path,
        "plan": plan.id.as_str(),
        "snapshot": plan.snapshot.as_str(),
    });
    if !publication.manifest.books.is_empty() {
        result["books_path"] = serde_json::to_value(
            async_fs_io::canonicalize(directory.join("books.json")).await?,
        )?;
        result["book_count"] = publication.manifest.books.len().into();
    }
    if let Some((ontologies, resources)) = counts {
        result["ontology_count"] = ontologies.into();
        result["resource_count"] = resources.into();
    }
    use std::io::Write;
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, &result)?;
    writeln!(stdout)?;
    stdout.flush()?;
    Ok(())
}

async fn collect_configured_family(
    dataset: Dataset,
    source: crate::app::ontology_family::FamilySource<'_>,
    definitions: Option<&Path>,
    project: Option<&str>,
    target: Option<&str>,
    concurrency: usize,
) -> Result<crate::app::ontology_family::CollectedFamily> {
    match (definitions, project, target) {
        (Some(definitions), Some(project), Some(target)) => {
            crate::app::ontology_family::collect_from(
                dataset,
                source,
                definitions,
                project,
                target,
                concurrency,
            )
            .await
        },
        (None, None, None) => {
            crate::app::ontology_family::collect_discovered_from(
                dataset,
                source,
                None,
                // build-family publishes one target.
                &grapharch_collectors_git::git::TargetSelection::Single,
                concurrency,
            )
            .await
        },
        _ => {
            anyhow::bail!(
                "definitions, project and target must be supplied together, \
                 or omitted to discover source hints"
            )
        },
    }
}

fn edition(value: &str) -> Result<Edition> { Edition::parse(value) }

/// External publication definitions, supplied together or not at all. Boxed
/// so the family command stays small on every platform.
#[derive(clap::Args)]
pub struct ExplicitDefinitions {
    /// Publication definitions file.
    #[arg(long, requires_all = ["project", "target"])]
    pub definitions: Option<PathBuf>,
    /// Project IRI defined by the definitions.
    #[arg(long, requires_all = ["definitions", "target"])]
    pub project:     Option<String>,
    /// Target IRI to publish.
    #[arg(long, requires_all = ["definitions", "project"])]
    pub target:      Option<String>,
}
