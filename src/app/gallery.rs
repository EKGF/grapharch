//! Build declared showcase fixtures and collect their published artifacts into
//! the documentation KG. Expected-error fixtures are explicit catalog entries.
pub(crate) use kept::GalleryMemory;
use {
    super::{showcase_configuration::ShowcaseConfiguration, showcases},
    crate::registry::renderers::Publisher,
    anyhow::{Context, Result, ensure},
    grapharch_collectors_asset::published_artifact::PublishedArtifactFile,
    grapharch_collectors_git::checkouts::Checkouts,
    grapharch_collectors_people::person::PERSON_SERVICE_UNAVAILABLE,
    grapharch_collectors_rdf::{RdfFile, unavailable::REMOTE_RDF_UNAVAILABLE},
    grapharch_collectors_repository::repository_publications::REPOSITORY_PUBLICATIONS_UNAVAILABLE,
    grapharch_core::{
        Collector,
        build_policy::BuildPolicy,
        collect_all,
        dataset::Dataset,
        definitions::{objects, text},
        diagnostics::{Diagnostic, Severity},
        namespace::{RDF_TYPE, term},
        network::{Network, NetworkError},
        publication_url::PublicationUrl,
        source_file::SourceRoot,
        view::RevisionView,
        writer::GraphWriter,
    },
    oxigraph::store::Store,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    runner::ShowcaseRunner,
    std::{
        collections::{BTreeSet, HashMap},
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
/// The documentation graph beside the artifacts of one showcase.
const GRAPH: &str = "documentation.nq";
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
    /// Its documentation graph, relative to the report.
    pub dataset_archive: Option<std::path::PathBuf>,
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
        let showcases = Showcases::build(
            gallery.cases,
            &root,
            &stage,
            project,
            dataset.network(),
        )
        .await;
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
        let built =
            Self::build(cases, root, stage.path(), project, network).await;
        Ok(Self { _stage: Some(stage), ..built })
    }

    /// Build every showcase beneath `stage_root`. One that fails is
    /// reported, and the others are still built.
    async fn build(
        cases: Vec<Case>,
        root: &Path,
        stage_root: &Path,
        project: &str,
        network: &Network,
    ) -> Self {
        // A showcase can be another project, whose definitions its owner
        // wrote: it gets none of this build's logins.
        let network = &network.without_logins();
        let names = SourceRoot::enclosing(root).await;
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
                    (
                        id,
                        source,
                        key,
                        build_case(case, root, stage_root, project, network)
                            .await,
                    )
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
                    }
                },
                Err(error) => {
                    report.offline = NetworkError::is_offline(&error) ||
                        error.is::<SourcesNotKept>();
                    let error = SourceRoot::at(stage_root)
                        .relative(&format!("{error:#}"));
                    report.error = Some(match &names {
                        Ok(names) => names.relative(&error),
                        Err(_) => error,
                    });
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
            if let Some(error) = &report.error {
                let diagnostic = if report.offline {
                    Diagnostic::new(
                        Severity::Error,
                        "showcase-unavailable",
                        format!(
                            "showcase {} is left out: no earlier build kept \
                             its sources ({error})",
                            report.source
                        ),
                        report.id.clone(),
                    )
                    .suggest("Build once without --offline to keep the sources")
                } else {
                    Diagnostic::new(
                        Severity::Error,
                        "showcase-build-failed",
                        error.clone(),
                        report.id.clone(),
                    )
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
                "urn:grapharch:gallery-bindings",
                "urn:grapharch:gallery-bindings",
                &format!("gallery-bindings-v2:{snapshot}"),
            )
            .await?;
        for quad in &self.metadata {
            stream.write(quad.clone()).await?;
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

struct BuiltCase {
    work:     Vec<Arc<dyn Collector>>,
    metadata: Vec<Quad>,
    bytes:    u64,
}

async fn build_case(
    case: Case,
    root: &Path,
    stage: &Path,
    project: &str,
    network: &Network,
) -> Result<BuiltCase> {
    let mut work: Vec<Arc<dyn Collector>> = Vec::new();
    let mut metadata = Vec::new();
    let mut total_bytes = 0u64;
    let case_started = std::time::Instant::now();
    let source = async_fs_io::canonicalize(root.join(&case.source)).await?;
    ensure!(
        source.starts_with(root),
        "showcase source escapes its declared root"
    );
    let cache = root
        .parent()
        .ok_or_else(|| {
            anyhow::anyhow!("showcase root requires a project directory")
        })?
        .join("output/cache/git");
    let (child, plans) = match case.runner {
        ShowcaseRunner::Authored => showcases::authored(&source).await?,
        ShowcaseRunner::RevisionBuild => {
            super::showcases_revision::build(
                &configuration(&case, &source).await?,
                &cache,
                network,
                case.publication.clone().ok_or_else(|| {
                    anyhow::anyhow!(
                        "revision-build showcase {} has no publication URL",
                        case.id
                    )
                })?,
            )
            .await?
        },
        ShowcaseRunner::Mkdocs => {
            super::showcases_mkdocs::configured(
                &configuration(&case, &source).await?,
                &cache,
                network,
            )
            .await?
        },
        ShowcaseRunner::Repository => {
            super::showcases_repository::configured(
                &configuration(&case, &source).await?,
                &cache,
                network,
            )
            .await?
        },
        ShowcaseRunner::OntologyFamily => {
            showcases::family_configured(
                &configuration(&case, &source).await?,
                &cache,
                network,
            )
            .await?
        },
        ShowcaseRunner::Skos => {
            super::showcases_semantic::skos(&source, network).await?
        },
        ShowcaseRunner::UseCases => showcases::use_cases(&source).await?,
        ShowcaseRunner::MixedSources => showcases::mixed(&source).await?,
        ShowcaseRunner::Specification => {
            showcases::specification(&source).await?
        },
        ShowcaseRunner::W3cSpecification => showcases::w3c(&source).await?,
    };
    // Every showcase renders through its issues; its error-severity issues
    // must then be exactly its declared ga:expectedDiagnostic codes.
    let policy = BuildPolicy::Lenient;
    let output = stage.join(&case.key);
    async_fs_io::ensure_dir(&output).await?;
    let output = async_fs_io::canonicalize(output).await?;
    let publications = showcases::publish(
        &Publisher::new(child.clone())
            .with_edition(grapharch_core::pdf_name::Edition::Default)
            .with_policy(policy),
        &plans,
        &output,
    )
    .await;
    // Archive the observed KG after the publication attempt, including any
    // diagnostics.
    let archive = output.join("documentation.nq");
    let temporary = output.join("documentation.nq.partial");
    let archived = async {
        child.export(temporary.clone()).await?;
        async_fs_io::rename(&temporary, &archive).await?;
        Ok::<_, anyhow::Error>(())
    }
    .await;
    let publications = match (publications, archived) {
        (Err(error), Err(archive_error)) => {
            anyhow::bail!(
                "{error:#}; could not archive diagnostics: {archive_error:#}"
            )
        },
        (Err(error), Ok(())) => return Err(error),
        (Ok(_), Err(error)) => return Err(error),
        (Ok(publications), Ok(())) => publications,
    };
    let actual: Vec<_> = publications
        .iter()
        .flat_map(|publication| {
            publication
                .manifest
                .diagnostics
                .iter()
                .filter(|d| matches!(d.severity, Severity::Error))
                .cloned()
        })
        .collect();
    if network.is_offline() &&
        let Some(missing) = actual.iter().find(|issue| {
            [
                REMOTE_RDF_UNAVAILABLE,
                PERSON_SERVICE_UNAVAILABLE,
                REPOSITORY_PUBLICATIONS_UNAVAILABLE,
            ]
            .contains(&issue.code.as_str())
        })
    {
        return Err(SourcesNotKept(missing.message.clone()).into());
    }
    let codes: BTreeSet<_> =
        actual.iter().map(|error| error.code.clone()).collect();
    ensure!(
        codes == case.expected && actual.len() == case.expected.len(),
        "showcase {} produced unexpected diagnostics: expected {:?}, observed \
         {:?} ({} diagnostics)",
        case.id,
        case.expected,
        codes,
        actual.len()
    );
    let prefix = format!("showcases/artifacts/{}/", case.key);
    let snapshot = child.snapshot().await?;
    let mut artifacts = HashMap::new();
    let mut output_order = 0u32;
    // bounded: one named PDF edition per publication of this case.
    let mut pdfs = std::collections::HashSet::new();
    for mut publication in publications {
        let target = NamedNode::new(&publication.manifest.target)?;
        let view = RevisionView::new(
            child.clone(),
            NamedNode::new(&publication.manifest.input_revision)?,
        );
        let title = grapharch_render_engine::page_title(&view, &target).await?;
        let mut graph = None;
        if let Some(placement) =
            super::graph_placement::GraphPlacement::of(&view, &target).await?
        {
            graph = Some(placement.adopt(&mut publication, &archive).await?);
        }
        let files = publication.manifest.files.clone();
        let pdf_name = publication.manifest.pdf.clone();
        for name in files {
            let file = publication.directory.join(&name);
            let relative = file
                .strip_prefix(&output)?
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("non-UTF-8 showcase path"))?
                .replace('\\', "/");
            let route = format!("{prefix}{relative}");
            let asset = if graph.as_ref() == Some(&name) {
                PublishedArtifactFile::graph(
                    project,
                    file.clone(),
                    route,
                    snapshot.clone(),
                )?
            } else {
                PublishedArtifactFile::new(project, file.clone(), route)?
            };
            total_bytes += async_fs_io::metadata(&file).await?.len();
            ensure!(
                total_bytes <=
                    grapharch_core::family_limits::RETAINED_ASSET_BYTES,
                "showcase artifacts exceed 512 MiB budget"
            );
            let is_pdf = pdf_name.as_deref() == Some(name.as_str());
            if is_pdf {
                pdfs.insert(relative.clone());
            }
            artifacts.insert(relative, asset.id());
            if name == "index.html" || is_pdf {
                metadata.push(quad(&case.id, "outputArtifact", asset.id()));
                metadata.push(quad(
                    &asset.id(),
                    "order",
                    Literal::from(output_order),
                ));
                output_order += 1;
                metadata.push(Quad::new(
                    asset.id(),
                    NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
                    Literal::new_simple_literal(format!(
                        "{title} ({})",
                        if name.ends_with("pdf") { "PDF" } else { "HTML" }
                    )),
                    GraphName::DefaultGraph,
                ));
            }
            work.push(Arc::new(asset));
        }
    }
    links::PublishedOutput::new(
        output.clone(),
        artifacts
            .keys()
            .cloned()
            .chain(["documentation.nq".to_owned()])
            .collect(),
    )
    .verify_links()
    .await
    .with_context(|| format!("showcase {} publishes broken links", case.id))?;
    let preview = artifact_selection(
        &artifacts,
        case.preview.as_deref(),
        |path| {
            Path::new(path)
                .file_name()
                .is_some_and(|name| name == "index.html")
        },
        "index.html",
        &case.id,
    )?
    .ok_or_else(|| {
        anyhow::anyhow!("showcase {} has no HTML preview", case.id)
    })?;
    let pdf = artifact_selection(
        &artifacts,
        case.pdf.as_deref(),
        |path| pdfs.contains(path),
        "PDF edition",
        &case.id,
    )?;
    if let Some(pdf) = pdf {
        metadata.push(quad(&case.id, "pdfArtifact", pdf.clone()));
    }
    metadata.extend([
        quad(&case.id, "previewArtifact", preview.clone()),
        quad(
            &case.id,
            "issueCount",
            Literal::from(actual.len() as i64),
        ),
    ]);
    let archive = output.join("documentation.nq");
    total_bytes += async_fs_io::metadata(&archive).await?.len();
    ensure!(
        total_bytes <= grapharch_core::family_limits::RETAINED_ASSET_BYTES,
        "showcase artifacts exceed 512 MiB budget"
    );
    let archive = PublishedArtifactFile::graph(
        project,
        archive,
        format!("{prefix}documentation.nq"),
        snapshot,
    )?;
    metadata.push(quad(&case.id, "datasetArtifact", archive.id()));
    work.push(Arc::new(archive));
    tracing::debug!(case = %case.id, elapsed_ms = case_started.elapsed().as_millis(), "showcase built");

    Ok(BuiltCase { work, metadata, bytes: total_bytes })
}

fn artifact_selection<'a>(
    artifacts: &'a HashMap<String, NamedNode>,
    selected: Option<&str>,
    candidate: impl Fn(&str) -> bool,
    filename: &str,
    case: &NamedNode,
) -> Result<Option<&'a NamedNode>> {
    if let Some(path) = selected {
        return artifacts.get(path).map(Some).ok_or_else(|| {
            anyhow::anyhow!("showcase {case} has no selected artifact {path}")
        });
    }
    let mut choices = artifacts.iter().filter(|(path, _)| candidate(path));
    let Some((_, asset)) = choices.next() else {
        return Ok(None);
    };
    ensure!(
        choices.next().is_none(),
        "showcase {case} requires explicit selection among multiple \
         {filename} artifacts"
    );
    Ok(Some(asset))
}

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

fn quad(subject: &NamedNode, field: &str, object: impl Into<Term>) -> Quad {
    Quad::new(
        subject.clone(),
        term(field),
        object,
        GraphName::DefaultGraph,
    )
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
    // Bounded: at most 16 registered cases can retain up to 512 aggregate
    // outputs, including ontology library pages and multiple PDF editions.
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

#[path = "gallery_kept.rs"]
mod kept;
#[path = "gallery_links.rs"]
mod links;
#[path = "gallery_runner.rs"]
mod runner;

#[cfg(test)]
#[path = "gallery_tests.rs"]
mod tests;
