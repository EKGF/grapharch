//! Independently invocable operations for the graph-backed publication
//! pipeline.

use {
    super::{
        assembly::Assembler,
        collect::{
            Collector,
            MarkdownFile,
            RdfFile,
            SparqlFile,
            W3cSpecificationFile,
        },
        dataset::Dataset,
        diagnostics::FailureMode,
        pdf_name::Edition,
        plan::{ResolvedPlan, TargetPlanner},
        render::{PublishOutcome, Publisher},
        scope::ScopeResolver,
        validate,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::{Result, ensure},
    clap::{Args, Subcommand, ValueEnum},
    oxigraph::{io::RdfFormat, store::Store},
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
            Dataset::sparql(serde_yaml::from_slice(&bytes)?).await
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
                Dataset::sparql(serde_yaml::from_slice(
                    &bounded_file(path, 64 * 1024).await?,
                )?)
                .await
            },
            (None, None) => Dataset::memory(),
            _ => anyhow::bail!("choose one KG backend"),
        }
    }
}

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
        request: Box<super::revision_build::BuildRequest>,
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
    BuildSite {
        /// Emit one versioned JSON result object on stdout; logs use stderr.
        #[arg(long)]
        json:        bool,
        #[arg(long)]
        source:      PathBuf,
        #[arg(long)]
        definitions: PathBuf,
        #[arg(long)]
        project:     String,
        #[arg(long)]
        target:      String,
        #[arg(long)]
        output_root: PathBuf,
        #[arg(long, default_value_t = 4)]
        concurrency: usize,
        /// Edition of this build: `default` for the declared default branch,
        /// otherwise the branch slug, `pr-<number>` or release version.
        /// Required whenever the target renders a PDF.
        #[arg(long, value_parser = edition)]
        edition:     Option<Edition>,
    },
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
    BuildFamily {
        /// Emit one versioned JSON result object on stdout; logs use stderr.
        #[arg(long)]
        json:             bool,
        #[command(flatten)]
        backend:          Box<BuildStoreOptions>,
        /// YAML list of stable collector identities and endpoint graph
        /// queries.
        #[arg(long,conflicts_with_all=["source","local_repository","github","git_repository"])]
        sparql_sources:   Option<PathBuf>,
        #[arg(long, required_unless_present_any = ["local_repository", "github", "git_repository", "sparql_sources"], conflicts_with_all = ["local_repository", "github", "git_repository"])]
        source:           Option<PathBuf>,
        /// Read a local Git clone's working tree directly.
        #[arg(long, conflicts_with_all = ["github", "git_repository"])]
        local_repository: Option<PathBuf>,
        /// Read OWNER/REPO on GitHub through a bare Git cache.
        #[arg(long, conflicts_with = "git_repository")]
        github:           Option<String>,
        /// Read any remote Git URL through a bare Git cache.
        #[arg(long)]
        git_repository:   Option<String>,
        /// Branch, full tag ref, or commit ID (defaults to remote HEAD).
        #[arg(long)]
        git_ref:          Option<String>,
        /// Bare-cache parent directory (defaults to the system temp cache).
        #[arg(long)]
        git_cache:        Option<PathBuf>,
        #[command(flatten)]
        explicit:         Box<ExplicitDefinitions>,
        #[arg(long)]
        output_root:      PathBuf,
        #[arg(long, default_value_t = 4)]
        concurrency:      usize,
        /// Edition of this build: `default` for the declared default branch,
        /// otherwise the branch slug, `pr-<number>` or release version.
        /// Required whenever the target renders a PDF.
        #[arg(long, value_parser = edition)]
        edition:          Option<Edition>,
    },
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
        /// Original publication URL, required only for w3c-specification.
        #[arg(long)]
        source_url: Option<String>,
    },
    /// Run the exact RDFS subclass profile over one explicit logical graph.
    Reason {
        #[command(flatten)]
        store:         StoreOptions,
        #[arg(long)]
        project:       String,
        #[arg(long, value_parser = ["rdfs-subclass"])]
        profile:       String,
        /// Select one original named graph by its IRI.
        #[arg(
            long,
            required_unless_present = "default_graph",
            conflicts_with = "default_graph"
        )]
        graph:         Option<String>,
        /// Select the original default graph.
        #[arg(long)]
        default_graph: bool,
        #[arg(long)]
        rounds:        std::num::NonZeroU32,
        #[arg(long)]
        inferred:      std::num::NonZeroU64,
        #[arg(long)]
        matches:       std::num::NonZeroU64,
        #[arg(long)]
        scratch_bytes: std::num::NonZeroU64,
    },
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
    SparqlEndpoint,
    W3cSpecification,
}

/// Dispatch one operation. No source access is required for
/// snapshot/query/resolve/export.
pub async fn run(
    command: &PublicationCommand,
    mode: FailureMode,
) -> Result<()> {
    match command {
        PublicationCommand::PrepareBookWorker {
            root,
            expected_engine,
            watch_parent,
        } => {
            if let Some(expected) = expected_engine {
                ensure!(
                    super::render::book_compiler_fingerprint() == *expected,
                    "book worker compiler fingerprint mismatch"
                );
            }
            if *watch_parent {
                let mut parent_input = tokio::io::stdin();
                tokio::select! {
                    result=super::render::prepare_book_worker(root)=>{result?;std::process::exit(0);},
                    _=parent_input.read_u8()=>{anyhow::bail!("book coordinator disconnected");}
                }
            } else {
                super::render::prepare_book_worker(root).await?;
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
                    super::render::book_compiler_fingerprint() == *expected,
                    "book worker compiler fingerprint mismatch"
                );
            }
            if *watch_parent {
                let mut parent_input = tokio::io::stdin();
                tokio::select! {
                    result=super::render::compile_book(root,main)=>{result?;std::process::exit(0);},
                    _=parent_input.read_u8()=>{anyhow::bail!("book coordinator disconnected");}
                }
            } else {
                super::render::compile_book(root, main).await?;
            }
        },
        PublicationCommand::PackageSite { config, output_root, mount } => {
            let package =
                super::hosting::package(config, output_root, mount.as_deref())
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
            let report = super::showcases::verify_gallery(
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
        PublicationCommand::BuildFamily {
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
        } => {
            let ExplicitDefinitions { definitions, project, target } =
                explicit.as_ref();
            ensure!(*concurrency > 0, "concurrency must be positive");
            let dataset = backend.open().await?;
            let built = if let Some(path) = sparql_sources {
                ensure!(
                    git_ref.is_none() && git_cache.is_none(),
                    "Git options require a Git source"
                );
                let configs = serde_yaml::from_slice::<
                    Vec<super::ontology_family::SparqlFamilyCollector>,
                >(
                    &bounded_file(path, 256 * 1024).await?
                )?;
                collect_configured_family(
                    dataset,
                    super::ontology_family::FamilySource::Sparql(&configs),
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
                    super::ontology_family::FamilySource::Directory(source),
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
                    super::ontology_family::FamilySource::LocalRepository(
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
                    super::ontology_family::FamilySource::RemoteRepository {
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
            let outcome = Publisher::new(built.dataset.clone())
                .with_book_workers(std::env::current_exe()?, 2)?
                .with_failure_mode(mode)
                .with_edition_input(edition.clone())
                .render(&built.plan, output_root)
                .await?;
            let PublishOutcome::Published(publication) = outcome else {
                anyhow::bail!("family publication was superseded")
            };
            built
                .dataset
                .export(output_root.join("documentation.nq"))
                .await?;
            super::graph_placement::GraphPlacement::retain_declared(
                &built.dataset,
                &publication,
                &output_root.join("documentation.nq"),
            )
            .await?;
            publication.manifest.ensure_publishable()?;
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
        },
        PublicationCommand::BuildSite {
            json,
            source,
            definitions,
            project,
            target,
            output_root,
            concurrency,
            edition,
        } => {
            let built = super::website::collect(
                source,
                definitions,
                project,
                target,
                *concurrency,
            )
            .await?;
            let outcome = Publisher::new(built.dataset.clone())
                .with_book_workers(std::env::current_exe()?, 2)?
                .with_failure_mode(mode)
                .with_edition_input(edition.clone())
                .render(&built.plan, output_root)
                .await?;
            let PublishOutcome::Published(publication) = outcome else {
                anyhow::bail!("website publication superseded")
            };
            built
                .dataset
                .export(output_root.join("documentation.nq"))
                .await?;
            super::graph_placement::GraphPlacement::retain_declared(
                &built.dataset,
                &publication,
                &output_root.join("documentation.nq"),
            )
            .await?;
            publication.manifest.ensure_publishable()?;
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
                .with_failure_mode(mode)
                .with_edition_input(edition.clone())
                .render(&plan, output_root)
                .await?
            {
                PublishOutcome::Published(publication) => {
                    println!("{}", publication.directory.display());
                    publication.manifest.ensure_publishable()?;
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
            tokio::task::spawn_blocking(move || -> Result<()> {
                let store = Store::new()?;
                // bounded: standalone definitions are capped at 256 KiB, not a
                // corpus.
                store.load_from_reader(RdfFormat::Turtle, bytes.as_slice())?;
                super::vocabulary::Vocabulary::require_store(&store, &source)?;
                super::catalogue::load(&store)?;
                validate(&store)
            })
            .await??;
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
                matches!(kind, SourceKind::W3cSpecification) ==
                    source_url.is_some(),
                "--source-url is required for w3c-specification and is \
                 invalid for other collector kinds"
            );
            let dataset = store.open().await?;
            let (writer, task) =
                GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
            let result = match kind {
                SourceKind::W3cSpecification => {
                    W3cSpecificationFile::new(
                        project,
                        collector,
                        source.clone(),
                        source_url.as_deref().ok_or_else(|| {
                            anyhow::anyhow!("missing --source-url")
                        })?,
                    )?
                    .collect(&writer)
                    .await
                },
                SourceKind::Markdown => {
                    async {
                        MarkdownFile::new(project, collector, source.clone())?
                            .collect(&writer)
                            .await?;
                        let images = super::collect::http_image_collectors(
                            &dataset, project,
                        )
                        .await?;
                        super::collect::collect_all(images, &writer, 8).await
                    }
                    .await
                },
                SourceKind::Sparql => {
                    SparqlFile::new(project, collector, source.clone())?
                        .collect(&writer)
                        .await
                },
                SourceKind::SparqlEndpoint => {
                    let config = serde_yaml::from_slice(
                        &bounded_file(source, 128 * 1024).await?,
                    )?;
                    super::collect::SparqlEndpointSource::new(
                        project, collector, config,
                    )?
                    .collect(&writer)
                    .await
                },
                SourceKind::Rdf => {
                    RdfFile::new(project, collector, source.clone())?
                        .collect(&writer)
                        .await
                },
            };
            drop(writer);
            task.await??;
            result?;
        },
        PublicationCommand::Reason {
            store,
            project,
            profile,
            graph,
            default_graph,
            rounds,
            inferred,
            matches,
            scratch_bytes,
        } => {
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
                super::dataset::reasoning::ReasoningConfig::new(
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
            super::mcp::serve(store.clone(), snapshot).await?;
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
    let mut file = tokio::fs::File::open(path).await?.take(limit + 1);
    // bounded: caller selects an explicit per-document byte limit.
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).await?;
    ensure!(
        bytes.len() as u64 <= limit,
        "{} exceeds operation byte limit",
        path.display()
    );
    Ok(bytes)
}

/// Versioned result for CI consumers. Paths come from the completed
/// publication, rather than assumptions about renderer destination layout.
async fn print_build_json(
    publication: &super::render::Publication,
    output_root: &std::path::Path,
    plan: &ResolvedPlan,
    counts: Option<(usize, usize)>,
) -> Result<()> {
    let directory = &publication.directory;
    let publication_path = tokio::fs::canonicalize(directory).await?;
    let pdf_path = match &publication.manifest.pdf {
        Some(name) => {
            Some(tokio::fs::canonicalize(directory.join(name)).await?)
        },
        None => None,
    };
    let kg_path =
        tokio::fs::canonicalize(output_root.join("documentation.nq")).await?;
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
            tokio::fs::canonicalize(directory.join("books.json")).await?,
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
    source: super::ontology_family::FamilySource<'_>,
    definitions: Option<&Path>,
    project: Option<&str>,
    target: Option<&str>,
    concurrency: usize,
) -> Result<super::ontology_family::CollectedFamily> {
    match (definitions, project, target) {
        (Some(definitions), Some(project), Some(target)) => {
            super::ontology_family::collect_from(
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
            super::ontology_family::collect_discovered_from(
                dataset,
                source,
                None,
                // build-family publishes one target.
                &super::collect::git::TargetSelection::Single,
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
