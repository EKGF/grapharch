//! The `publication` commands: builds from explicit definitions.

use {
    crate::registry::renderers::{PublishOutcome, Publisher},
    anyhow::{Context, Result, ensure},
    clap::{Args, Subcommand},
    grapharch_core::{
        dataset::Dataset,
        issue_listing::IssueListing,
        network::Network,
        pdf_name::Edition,
        resolved_plan::ResolvedPlan,
        stage_clock::StageClock,
    },
    std::path::{Path, PathBuf},
};

#[derive(Args)]
pub struct BuildStoreOptions {
    #[arg(long, conflicts_with = "sparql_store")]
    store:        Option<PathBuf>,
    #[arg(long)]
    sparql_store: Option<PathBuf>,
}
impl BuildStoreOptions {
    /// The store, for a command that may use the network: these commands
    /// have no `--offline`.
    async fn open(&self) -> Result<Dataset> {
        let dataset = match (&self.store, &self.sparql_store) {
            (Some(path), None) => Dataset::open(path.clone()).await,
            (None, Some(path)) => {
                Dataset::sparql(grapharch_yaml::from_slice(
                    &bounded_file(path, 64 * 1024).await?,
                )?)
                .await
            },
            (None, None) => Dataset::memory(),
            _ => anyhow::bail!("choose one KG backend"),
        }?;
        Ok(dataset.with_network(Network::online()))
    }
}

mod args;
pub use args::{BuildFamilyArgs, BuildSiteArgs};

/// Builds from explicit publication definitions.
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
    /// Collect an explicitly registered family of RDF ontologies and publish
    /// its reference.
    BuildFamily(BuildFamilyArgs),
}

/// Dispatch one operation.
pub async fn run(
    command: &PublicationCommand,
    policy: grapharch_core::build_policy::BuildPolicy,
    listing: IssueListing,
) -> Result<()> {
    match command {
        PublicationCommand::RefreshKnownVocabularies { registry, output } => {
            grapharch_known_vocabularies::refresh(registry, output).await?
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
                let configs = grapharch_yaml::from_slice::<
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
            let PublishOutcome::Published(mut publication) = outcome else {
                anyhow::bail!("family publication was superseded")
            };
            clock.lap("render");
            built
                .dataset
                .export(output_root.join("documentation.nq"))
                .await?;
            crate::app::graph_placement::GraphPlacement::retain_declared(
                &built.dataset,
                &mut publication,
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
            publication.conclude(listing)?;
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
            let PublishOutcome::Published(mut publication) = outcome else {
                anyhow::bail!("website publication superseded")
            };
            clock.lap("render");
            built
                .dataset
                .export(output_root.join("documentation.nq"))
                .await?;
            crate::app::graph_placement::GraphPlacement::retain_declared(
                &built.dataset,
                &mut publication,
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
            publication.conclude(listing)?;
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
