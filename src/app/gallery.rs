//! Build declared showcase fixtures and collect their published artifacts into
//! the documentation KG. Expected-error fixtures are explicit catalog entries.
pub(in crate::app) use case::PublishedCase;
pub(crate) use kept::GalleryMemory;
pub use versions::ShowcaseVersion;
use {
    super::showcase_configuration::ShowcaseConfiguration,
    anyhow::{Result, ensure},
    case::{CaseBuild, GRAPH},
    grapharch_collectors_git::checkouts::Checkouts,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        collect_all,
        dataset::Dataset,
        definitions::{objects, text},
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity},
        namespace::{RDF_TYPE, term},
        network::{Network, NetworkError},
        publication_url::PublicationUrl,
        source_file::SourceRoot,
        writer::GraphWriter,
    },
    oxigraph::store::Store,
    oxrdf::{GraphName, NamedNode, Quad, Term},
    runner::ShowcaseRunner,
    std::{
        collections::BTreeSet,
        path::{Component, Path},
        sync::Arc,
    },
    tokio::io::AsyncReadExt,
};

struct Case {
    id:          NamedNode,
    key:         String,
    runner:      ShowcaseRunner,
    source:      String,
    preview:     Option<String>,
    pdf:         Option<String>,
    expected:    BTreeSet<String>,
    /// Deployed location of this case's artifacts, supplied to an
    /// exact-revision build by the gallery rather than by its definitions.
    publication: Option<PublicationUrl>,
}

/// The directory of a verification that holds the artifacts of its showcases.
const ARTIFACTS: &str = "artifacts";
/// What adds the artifacts and the issues of the showcases to the graph.
const BINDINGS: &str = "urn:grapharch:gallery-bindings";
/// The documentation graph of a verification.
const VERIFICATION: &str = "verification.nq";

/// Complete, bounded coverage of the declared showcase suite.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct GalleryReport {
    pub schema_version:  u32,
    pub succeeded:       bool,
    pub cases:           Vec<ShowcaseReport>,
    /// Its documentation graph, relative to the report.
    pub dataset_archive: Option<std::path::PathBuf>,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ShowcaseReport {
    pub id:              String,
    pub source:          String,
    pub succeeded:       bool,
    pub error:           Option<String>,
    /// An offline build has no copy of a source: the showcase is left out,
    /// which is no failure of the showcase.
    #[serde(skip)]
    pub(crate) offline:  bool,
    /// Why it shows its fixed commit instead of the newest one.
    #[serde(skip)]
    pub(crate) outdated: Option<String>,
    /// Its documentation graph, relative to the report.
    pub dataset_archive: Option<std::path::PathBuf>,
}
impl ShowcaseReport {
    /// Why the showcase is left out.
    fn failure(&self) -> Option<Diagnostic> {
        let error = self.error.as_ref()?;
        let failure = |code, message| {
            Diagnostic::new(Severity::Error, code, message, self.id.clone())
        };
        Some(
            if self.offline {
                failure(
                    "showcase-unavailable",
                    format!(
                        "showcase {} is left out: no earlier build kept its \
                         sources ({error})",
                        self.source
                    ),
                )
                .suggest("Build once without --offline to keep the sources")
            } else {
                failure("showcase-build-failed", error.clone())
            },
        )
    }

    /// Why the showcase does not show the newest commit.
    fn outdated(&self) -> Option<Diagnostic> {
        self.outdated.as_ref().map(|reason| {
            Diagnostic::new(
                Severity::Warning,
                "showcase-newest-failed",
                reason.clone(),
                self.id.clone(),
            )
            .suggest(
                "Repair the repository or GraphArch; the next build tries the \
                 newest commit again",
            )
        })
    }
}

impl GalleryReport {
    fn of(cases: &[ShowcaseReport]) -> Self {
        Self {
            schema_version:  1,
            succeeded:       cases
                .iter()
                .all(|case| case.succeeded || case.offline),
            cases:           cases.to_vec(),
            dataset_archive: None,
        }
    }

    pub fn ensure_success(&self) -> Result<()> {
        let failures = self
            .cases
            .iter()
            .filter(|case| !case.offline)
            .filter_map(|case| {
                case.error.as_ref().map(|error| {
                    format!("{} [{}]: {error}", case.id, case.source)
                })
            })
            .collect::<Vec<_>>();
        ensure!(
            self.succeeded,
            "showcase verification failed:\n{}",
            failures.join("\n")
        );
        Ok(())
    }
}

pub(crate) async fn collect(
    root: &Path,
    dataset: &Dataset,
    writer: &GraphWriter,
    project: &str,
    memory: &GalleryMemory,
) -> Result<()> {
    let build = memory.begin(root, project).await?;
    let gallery = Gallery::read(root, dataset, writer, project).await?;
    let showcases = build.showcases(gallery.cases, dataset.network()).await?;
    showcases
        .contribute(dataset, writer, project, &gallery.observed)
        .await?;
    GalleryReport::of(&showcases.reports).ensure_success()
}

/// Retain per-case evidence even when one or more live showcases fail.
pub async fn verify(
    dataset: Dataset,
    root: &Path,
    project: &str,
    output: &Path,
    version: ShowcaseVersion,
) -> Result<GalleryReport> {
    async_fs_io::ensure_dir(output).await?;
    let output = async_fs_io::canonicalize(output).await?;
    let mut entries = async_fs_io::DirectoryReader::open(&output).await?;
    ensure!(
        entries.next().await?.is_none(),
        "gallery verification output must be new or empty; stale artifacts \
         are not reused"
    );
    let root = async_fs_io::canonicalize(root).await?;
    let stage = output.join(ARTIFACTS);
    async_fs_io::create_dir(&stage).await?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 16, 4 * 1024 * 1024)?;
    let writer = writer.identifying(Arc::new(
        Checkouts::of(&NamedNode::new(project)?, &root).await?,
    ));
    let result = async {
        let gallery = Gallery::read(&root, &dataset, &writer, project).await?;
        let build = CaseBuild {
            root: &root,
            stage: &stage,
            project,
            // A showcase can be another project, whose definitions its owner
            // wrote: it gets none of this build's logins.
            network: &dataset.network().without_logins(),
        };
        let cases = if version == ShowcaseVersion::Newest {
            build.followed(gallery.cases).await?
        } else {
            gallery.cases
        };
        let showcases = Showcases::build(cases, &build, version).await;
        showcases
            .contribute(&dataset, &writer, project, &gallery.observed)
            .await?;
        anyhow::Ok(GalleryReport::of(&showcases.reports))
    }
    .await;
    drop(writer);
    worker.await??;
    let mut report = result?;
    dataset.export(output.join(VERIFICATION)).await?;
    report.dataset_archive = Some(VERIFICATION.into());
    async_fs_io::write_bytes(
        output.join("report.json"),
        (serde_json::to_vec_pretty(&report)?).as_ref(),
    )
    .await?;
    Ok(report)
}

/// The declared showcases, and the snapshot that declares them.
struct Gallery {
    cases:    Vec<Case>,
    observed: NamedNode,
}

impl Gallery {
    async fn read(
        root: &Path,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &str,
    ) -> Result<Self> {
        let registry = root.join("showcases.ttl");
        let mut file = async_fs_io::AsyncFile::open(&registry)
            .await?
            .take(256 * 1024 + 1);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).await?;
        ensure!(
            bytes.len() <= 256 * 1024,
            "showcase registry exceeds byte budget"
        );
        let cases = read(&bytes, &NamedNode::new(project)?).await?;
        RdfFile::new(
            project,
            "urn:grapharch:showcase-registry",
            SourceRoot::enclosing(root).await?.file(registry),
        )?
        .collect(writer)
        .await?;
        Ok(Self {
            cases,
            observed: dataset.snapshot_for(project).await?,
        })
    }
}

/// The built showcases, ready to join the documentation graph.
struct Showcases {
    reports:  Vec<ShowcaseReport>,
    work:     Vec<Arc<dyn Collector>>,
    metadata: Vec<Quad>,
    /// The artifacts of `work`, when they are this gallery's own.
    _stage:   Option<tempfile::TempDir>,
}

impl Showcases {
    /// Build every showcase in a directory that goes when they do.
    async fn staged(
        cases: Vec<Case>,
        root: &Path,
        project: &str,
        network: &Network,
    ) -> Result<Self> {
        let stage = tempfile::tempdir()?;
        let built = Self::build(
            cases,
            &CaseBuild {
                root,
                stage: stage.path(),
                project,
                network: &network.without_logins(),
            },
            ShowcaseVersion::NewestOrFixed,
        )
        .await;
        Ok(Self { _stage: Some(stage), ..built })
    }

    /// Build every showcase. One that fails is reported, and the others are
    /// still built.
    async fn build(
        cases: Vec<Case>,
        build: &CaseBuild<'_>,
        version: ShowcaseVersion,
    ) -> Self {
        let (root, stage_root) = (build.root, build.stage);
        let names = SourceRoot::enclosing(root).await;
        // Paths of this machine say nothing to a reader.
        let shorten = |message: &str| {
            let message = SourceRoot::at(stage_root).relative(message);
            match &names {
                Ok(names) => names.relative(&message),
                Err(_) => message,
            }
        };
        let mut work: Vec<Arc<dyn Collector>> = Vec::new();
        let mut metadata = Vec::new();
        let mut total_bytes = 0u64;
        let build_started = std::time::Instant::now();
        let mut reports = Vec::new();
        use futures::StreamExt;
        let mut pending = futures::stream::iter(cases)
            .map(|case| {
                async move {
                    let id = case.id.as_str().to_owned();
                    let source = case.source.clone();
                    let key = case.key.clone();
                    (id, source, key, build.case(&case, version).await)
                }
            })
            .buffer_unordered(2);
        while let Some((id, source, key, result)) = pending.next().await {
            let mut report = ShowcaseReport {
                id,
                source,
                succeeded: false,
                error: None,
                offline: false,
                outdated: None,
                dataset_archive: stage_root
                    .join(&key)
                    .join(GRAPH)
                    .is_file()
                    .then(|| format!("{ARTIFACTS}/{key}/{GRAPH}").into()),
            };
            match result {
                Ok(built) => {
                    if total_bytes + built.bytes >
                        grapharch_core::family_limits::RETAINED_ASSET_BYTES
                    {
                        report.error = Some(
                            "showcase artifacts exceed 512 MiB gallery budget"
                                .into(),
                        );
                    } else {
                        total_bytes += built.bytes;
                        work.extend(built.work);
                        metadata.extend(built.metadata);
                        report.succeeded = true;
                        report.outdated = built
                            .newest_failed
                            .map(|failed| shorten(failed.message()));
                    }
                },
                Err(error) => {
                    report.offline = NetworkError::is_offline(&error) ||
                        error.is::<SourcesNotKept>();
                    report.error = Some(shorten(&format!("{error:#}")));
                },
            }
            reports.push(report);
        }
        reports.sort_by(|left, right| left.id.cmp(&right.id));
        tracing::debug!(
            elapsed_ms = build_started.elapsed().as_millis(),
            "all showcase artifacts built"
        );
        Self { reports, work, metadata, _stage: None }
    }

    fn succeeded(&self) -> bool {
        self.reports.iter().all(|report| report.succeeded)
    }

    /// Record the failures, and collect the artifacts of the showcases that
    /// were built.
    async fn contribute(
        &self,
        dataset: &Dataset,
        writer: &GraphWriter,
        project: &str,
        observed: &NamedNode,
    ) -> Result<()> {
        let started = std::time::Instant::now();
        for report in &self.reports {
            let Some(diagnostic) = report.failure() else {
                continue;
            };
            grapharch_core::diagnostics::record(
                dataset,
                &grapharch_core::diagnostics::SourceContext {
                    project,
                    processor: &report.id,
                    source: &report.source,
                    stage: "showcase-verification",
                    input_revision: Some(observed),
                },
                diagnostic,
            )
            .await?;
        }
        validate_artifact_count(self.work.len())?;
        collect_all(self.work.iter().cloned(), writer, 4).await?;
        tracing::debug!(
            elapsed_ms = started.elapsed().as_millis(),
            "showcase artifacts collected"
        );
        let snapshot = dataset.snapshot_for(project).await?;
        let mut stream = writer
            .begin(
                project,
                BINDINGS,
                BINDINGS,
                &format!("gallery-bindings-v2:{snapshot}"),
            )
            .await?;
        for quad in &self.metadata {
            stream.write(quad.clone()).await?;
        }
        // The issue report of the website lists these.
        for report in &self.reports {
            if let Some(outdated) = report.outdated() {
                Observer {
                    project,
                    processor: BINDINGS,
                    source: &report.source,
                }
                .contribute(
                    &mut stream,
                    &NamedNode::new(&report.id)?,
                    outdated,
                )
                .await?;
            }
        }
        for report in self.reports.iter().filter(|report| report.offline) {
            stream
                .write(Quad::new(
                    NamedNode::new(&report.id)?,
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("UnavailableShowcase"),
                    GraphName::DefaultGraph,
                ))
                .await?;
        }
        stream.complete().await
    }
}

/// An offline build has no copy of something that a showcase reads.
#[derive(Debug)]
struct SourcesNotKept(String);

impl std::fmt::Display for SourcesNotKept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SourcesNotKept {}

fn optional_text(
    store: &Store,
    subject: &NamedNode,
    field: &str,
) -> Result<Option<String>> {
    let mut values = objects(store, subject, field)?;
    let value = values.next().transpose()?;
    ensure!(
        values.next().is_none(),
        "showcase {field} must have at most one value"
    );
    match value {
        None => Ok(None),
        Some(Term::Literal(value)) => Ok(Some(value.value().to_owned())),
        _ => anyhow::bail!("showcase {field} must be a literal"),
    }
}

async fn read(bytes: &[u8], project: &NamedNode) -> Result<Vec<Case>> {
    let store = Store::new()?;
    grapharch_rdf_io::rdf::RdfDocument::new(
        bytes,
        grapharch_rdf_io::rdf::RdfSyntax::Turtle,
        "urn:grapharch:gallery",
    )
    .load(&store)
    .await?;
    let artifacts = artifacts_url(&store, project)?;
    let mut cases = Vec::new();
    let mut keys = BTreeSet::new();
    for object in objects(&store, project, "showcase")? {
        let Term::NamedNode(id) = object? else {
            anyhow::bail!("showcase must be an IRI")
        };
        ensure!(
            store.contains(
                Quad::new(
                    id.clone(),
                    NamedNode::new_unchecked(RDF_TYPE),
                    term("Showcase"),
                    GraphName::DefaultGraph
                )
                .as_ref()
            )?,
            "showcase must be declared"
        );
        let source = text(&store, &id, "source")?;
        let key = text(&store, &id, "slug")?;
        ensure!(
            !key.is_empty() &&
                key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "invalid showcase slug"
        );
        ensure!(
            keys.insert(key.clone()),
            "duplicate showcase identity"
        );
        let preview = optional_text(&store, &id, "previewPath")?;
        let pdf = optional_text(&store, &id, "pdfPath")?;
        for path in std::iter::once(source.as_str())
            .chain(preview.as_deref())
            .chain(pdf.as_deref())
        {
            ensure!(
                !path.is_empty() &&
                    Path::new(path)
                        .components()
                        .all(|part| matches!(part, Component::Normal(_))),
                "invalid showcase path {path}"
            );
        }
        let expected = objects(&store, &id, "expectedDiagnostic")?
            .map(|term| {
                match term? {
                    Term::Literal(code) => Ok(code.value().to_owned()),
                    _ => anyhow::bail!("expected diagnostic must be a literal"),
                }
            })
            .collect::<Result<_>>()?;
        let runner = runner(&store, &id)?;
        let publication = match (runner, &artifacts) {
            (ShowcaseRunner::RevisionBuild, Some(artifacts)) => {
                Some(PublicationUrl::try_new(&format!(
                    "{}{key}/",
                    artifacts.as_str()
                ))?)
            },
            (ShowcaseRunner::RevisionBuild, None) => {
                anyhow::bail!(
                    "{id} is an exact-revision showcase; {project} requires \
                     ga:showcaseArtifactsUrl, the deployed location its \
                     publication URL derives from"
                )
            },
            _ => None,
        };
        cases.push(Case {
            runner,
            id,
            key,
            source,
            preview,
            pdf,
            expected,
            publication,
        });
        ensure!(
            cases.len() <= 16,
            "gallery exceeds 16-showcase budget"
        );
    }
    ensure!(!cases.is_empty(), "showcase registry is empty");
    Ok(cases)
}

/// The run configuration a registered showcase names with `ga:source`; it
/// must describe that same showcase.
async fn configuration(
    case: &Case,
    source: &Path,
) -> Result<ShowcaseConfiguration> {
    let configuration = ShowcaseConfiguration::read(source).await?;
    ensure!(
        configuration.id() == &case.id,
        "{} configures {}, not the registered showcase {}",
        case.source,
        configuration.id(),
        case.id
    );
    Ok(configuration)
}

/// The deployed directory under which every showcase publishes its
/// artifacts at its slug.
fn artifacts_url(
    store: &Store,
    project: &NamedNode,
) -> Result<Option<PublicationUrl>> {
    let mut values = objects(store, project, "showcaseArtifactsUrl")?;
    let Some(value) = values.next().transpose()? else {
        return Ok(None);
    };
    ensure!(
        values.next().transpose()?.is_none(),
        "{project} has conflicting showcaseArtifactsUrl values"
    );
    let Term::NamedNode(url) = value else {
        anyhow::bail!("{project} showcaseArtifactsUrl must be an IRI")
    };
    Ok(Some(PublicationUrl::try_new(url.as_str())?))
}

fn validate_artifact_count(count: usize) -> Result<()> {
    // Bounded: at most 16 registered cases, whose websites have a file for
    // each page.
    // The independent 512 MiB retained-byte budget also remains enforced.
    ensure!(
        count <= grapharch_core::family_limits::GALLERY_ARTIFACTS,
        "showcase gallery exceeds {}-artifact budget",
        grapharch_core::family_limits::GALLERY_ARTIFACTS
    );
    Ok(())
}

fn runner(store: &Store, id: &NamedNode) -> Result<ShowcaseRunner> {
    let mut runners = objects(store, id, "showcaseRunner")?;
    let Some(runner) = runners.next().transpose()? else {
        anyhow::bail!("{id} missing showcaseRunner")
    };
    ensure!(
        runners.next().transpose()?.is_none(),
        "{id} has conflicting showcaseRunner values"
    );
    let Term::NamedNode(runner) = runner else {
        anyhow::bail!("{id} showcaseRunner must be an IRI")
    };
    ShowcaseRunner::from_node(&runner)
}

#[path = "gallery_case.rs"]
mod case;
#[path = "gallery_kept.rs"]
mod kept;
#[path = "gallery_links.rs"]
mod links;
#[path = "gallery_runner.rs"]
mod runner;
#[path = "gallery_versions.rs"]
mod versions;

#[cfg(test)]
#[path = "gallery_tests.rs"]
mod tests;
