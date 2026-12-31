//! Build one showcase, check what it wrote, and make its files artifacts of
//! the gallery.
use {
    super::{
        Case,
        SourcesNotKept,
        configuration,
        links,
        runner::ShowcaseRunner,
        versions::{FollowedCase, NewestFailed, ShowcaseVersion},
    },
    crate::{
        app::{
            quick_build::BuiltSite,
            showcases,
            showcases_mkdocs,
            showcases_repository,
            showcases_revision,
            showcases_semantic,
        },
        registry::renderers::{Publication, Publisher},
    },
    anyhow::{Context, Result, ensure},
    grapharch_collectors_asset::published_artifact::PublishedArtifactFile,
    grapharch_collectors_people::person::PERSON_SERVICE_UNAVAILABLE,
    grapharch_collectors_rdf::unavailable::REMOTE_RDF_UNAVAILABLE,
    grapharch_collectors_repository::repository_publications::REPOSITORY_PUBLICATIONS_UNAVAILABLE,
    grapharch_core::{
        Collector,
        build_policy::BuildPolicy,
        diagnostics::{Diagnostic, Severity},
        family_limits::{SHOWCASE_ARTIFACTS, SHOWCASE_BYTES},
        namespace::term,
        network::Network,
        view::RevisionView,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{
        collections::{BTreeSet, HashMap},
        path::{Path, PathBuf},
        sync::Arc,
    },
};

/// The documentation graph beside the artifacts of one showcase.
pub(super) const GRAPH: &str = "documentation.nq";

pub(super) struct BuiltCase {
    pub(super) work:          Vec<Arc<dyn Collector>>,
    pub(super) metadata:      Vec<Quad>,
    pub(super) bytes:         u64,
    pub(super) newest_failed: Option<NewestFailed>,
}

/// One publication of a showcase.
struct CasePublication {
    publication: Publication,
    title:       String,
    /// Its files that hold a documentation graph.
    // bounded: the files of the publication.
    graphs: BTreeSet<String>,
}

/// What a showcase wrote, before it joins the gallery.
pub(in crate::app) struct PublishedCase {
    // bounded: the targets of one showcase.
    publications: Vec<CasePublication>,
    issues:       Vec<Diagnostic>,
    /// What its documentation graph holds.
    snapshot:     NamedNode,
}

impl PublishedCase {
    /// What `grapharch build` published.
    pub(in crate::app) fn built(site: BuiltSite) -> Result<Self> {
        let issues = site.issues();
        let publications: Vec<_> = site
            .into_publications()
            .into_iter()
            .map(|(title, publication)| {
                CasePublication {
                    graphs: publication
                        .manifest
                        .files
                        .iter()
                        .filter(|file| file.ends_with(".nq"))
                        .cloned()
                        .collect(),
                    title,
                    publication,
                }
            })
            .collect(); // bounded: the targets of one build.
        let first = publications.first().context("nothing was published")?;
        Ok(Self {
            snapshot: NamedNode::new(
                &first.publication.manifest.input_revision,
            )?,
            publications,
            issues,
        })
    }
}

/// Where and for whom the showcases of one gallery are built.
pub(super) struct CaseBuild<'a> {
    /// The directory of the registry.
    pub(super) root:    &'a Path,
    /// The parent of the output of each showcase.
    pub(super) stage:   &'a Path,
    pub(super) project: &'a str,
    pub(super) network: &'a Network,
}

impl CaseBuild<'_> {
    pub(super) async fn case(
        &self,
        case: &Case,
        version: ShowcaseVersion,
    ) -> Result<BuiltCase> {
        let started = std::time::Instant::now();
        let built = if case.runner == ShowcaseRunner::RepositoryBuild {
            FollowedCase::read(self, case).await?.built(version).await?
        } else {
            let output = self.output(case).await?;
            let published = self.publish(case, &output).await?;
            self.collect(case, &output, published).await?
        };
        tracing::debug!(case = %case.id, elapsed_ms = started.elapsed().as_millis(), "showcase built");
        Ok(built)
    }

    /// The showcases among `cases` that follow a repository.
    pub(super) async fn followed(&self, cases: Vec<Case>) -> Result<Vec<Case>> {
        let mut followed = Vec::new(); // bounded: the registered showcases.
        for case in cases {
            if case.runner == ShowcaseRunner::RepositoryBuild &&
                FollowedCase::read(self, &case).await?.follows()
            {
                followed.push(case);
            }
        }
        Ok(followed)
    }

    pub(super) async fn source(&self, case: &Case) -> Result<PathBuf> {
        let source =
            async_fs_io::canonicalize(self.root.join(&case.source)).await?;
        ensure!(
            source.starts_with(self.root),
            "showcase source escapes its declared root"
        );
        Ok(source)
    }

    /// The Git repositories that earlier builds fetched.
    pub(super) fn cache(&self) -> Result<PathBuf> {
        Ok(self
            .root
            .parent()
            .context("showcase root requires a project directory")?
            .join("output/cache/git"))
    }

    /// The directory of the output of `case`, which is empty.
    pub(super) async fn output(&self, case: &Case) -> Result<PathBuf> {
        let output = self.stage.join(&case.key);
        if async_fs_io::try_exists(&output).await? {
            async_fs_io::remove_dir_all(&output).await?;
        }
        async_fs_io::ensure_dir(&output).await?;
        Ok(async_fs_io::canonicalize(output).await?)
    }

    /// Collect and render `case`, whose sources are here or at a fixed
    /// commit.
    async fn publish(
        &self,
        case: &Case,
        output: &Path,
    ) -> Result<PublishedCase> {
        let network = self.network;
        let source = self.source(case).await?;
        let cache = self.cache()?;
        let (child, plans) = match case.runner {
            ShowcaseRunner::Authored => showcases::authored(&source).await?,
            ShowcaseRunner::RevisionBuild => {
                showcases_revision::build(
                    &configuration(case, &source).await?,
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
                showcases_mkdocs::configured(
                    &configuration(case, &source).await?,
                    &cache,
                    network,
                )
                .await?
            },
            ShowcaseRunner::Repository => {
                showcases_repository::configured(
                    &configuration(case, &source).await?,
                    &cache,
                    network,
                )
                .await?
            },
            ShowcaseRunner::OntologyFamily => {
                showcases::family_configured(
                    &configuration(case, &source).await?,
                    &cache,
                    network,
                )
                .await?
            },
            ShowcaseRunner::RepositoryBuild => {
                anyhow::bail!("a repository build publishes its own output")
            },
            ShowcaseRunner::Skos => {
                showcases_semantic::skos(&source, network).await?
            },
            ShowcaseRunner::UseCases => showcases::use_cases(&source).await?,
            ShowcaseRunner::MixedSources => showcases::mixed(&source).await?,
            ShowcaseRunner::Specification => {
                showcases::specification(&source).await?
            },
            ShowcaseRunner::W3cSpecification => showcases::w3c(&source).await?,
        };
        // Every showcase renders through its issues; its error-severity issues
        // must then have exactly its declared ga:expectedDiagnostic codes, each
        // for any number of resources.
        let policy = BuildPolicy::Lenient;
        let publications = showcases::publish(
            &Publisher::new(child.clone())
                .with_edition(grapharch_core::pdf_name::Edition::Default)
                .with_policy(policy),
            &plans,
            output,
        )
        .await;
        // Archive the observed KG after the publication attempt, including any
        // diagnostics.
        let archive = output.join(GRAPH);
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
                    "{error:#}; could not archive diagnostics: \
                     {archive_error:#}"
                )
            },
            (Err(error), Ok(())) => return Err(error),
            (Ok(_), Err(error)) => return Err(error),
            (Ok(publications), Ok(())) => publications,
        };
        let mut published = PublishedCase {
            publications: Vec::new(),
            issues:       publications
                .iter()
                .flat_map(|publication| &publication.manifest.diagnostics)
                .cloned()
                .collect(),
            snapshot:     child.snapshot().await?,
        };
        for mut publication in publications {
            let target = NamedNode::new(&publication.manifest.target)?;
            let view = RevisionView::new(
                child.clone(),
                NamedNode::new(&publication.manifest.input_revision)?,
            );
            let title = grapharch_render_engine::title(&view, &target).await?;
            let mut graphs = BTreeSet::new(); // bounded: one.
            if let Some(placement) =
                crate::app::graph_placement::GraphPlacement::of(&view, &target)
                    .await?
            {
                graphs
                    .insert(placement.adopt(&mut publication, &archive).await?);
            }
            published.publications.push(CasePublication {
                publication,
                title,
                graphs,
            });
        }
        Ok(published)
    }

    /// Check what `case` published in `output`, and make it part of the
    /// gallery.
    pub(super) async fn collect(
        &self,
        case: &Case,
        output: &Path,
        published: PublishedCase,
    ) -> Result<BuiltCase> {
        let (project, network) = (self.project, self.network);
        let PublishedCase { publications, issues, snapshot } = published;
        let mut work: Vec<Arc<dyn Collector>> = Vec::new(); // bounded: SHOWCASE_ARTIFACTS.
        let mut metadata = Vec::new();
        let mut total_bytes = 0u64;
        let actual: Vec<_> = issues
            .into_iter()
            .filter(|issue| matches!(issue.severity, Severity::Error))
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
            codes == case.expected,
            "showcase {} produced unexpected diagnostics: expected {:?}, \
             observed {:?} ({} diagnostics){}",
            case.id,
            case.expected,
            codes,
            actual.len(),
            actual
                .first()
                .map(|issue| format!(", first: {}", issue.message))
                .unwrap_or_default()
        );
        let prefix = format!("showcases/artifacts/{}/", case.key);
        let mut artifacts = HashMap::new();
        let mut output_order = 0u32;
        // bounded: one named PDF edition per publication of this case.
        let mut pdfs = std::collections::HashSet::new();
        for CasePublication { publication, title, graphs } in publications {
            let files = publication.manifest.files.clone();
            let pdf_name = publication.manifest.pdf.clone();
            for name in files {
                let file = publication.directory.join(&name);
                let relative = file
                    .strip_prefix(output)?
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("non-UTF-8 showcase path"))?
                    .replace('\\', "/");
                let route = format!("{prefix}{relative}");
                let asset = if graphs.contains(&name) {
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
                    total_bytes <= SHOWCASE_BYTES &&
                        work.len() < SHOWCASE_ARTIFACTS,
                    "the showcase exceeds {SHOWCASE_ARTIFACTS} files or {} MiB",
                    SHOWCASE_BYTES / (1024 * 1024)
                );
                // The PDF of a specification within a website is a file of that
                // website.
                let is_pdf = pdf_name.as_deref() == Some(name.as_str()) ||
                    case.pdf.as_deref() == Some(relative.as_str());
                if is_pdf {
                    pdfs.insert(relative.clone());
                }
                artifacts.insert(relative.clone(), asset.id());
                // Neither is a page within that website that the gallery shows
                // first a publication of its own.
                let is_preview =
                    case.preview.as_deref() == Some(relative.as_str());
                if name == "index.html" || is_preview || is_pdf {
                    let shown = match name.strip_suffix("/index.html") {
                        Some(page) => format!("{title}: {page}"),
                        None => title.clone(),
                    };
                    metadata.push(quad(&case.id, "outputArtifact", asset.id()));
                    metadata.push(quad(
                        &asset.id(),
                        "order",
                        Literal::from(output_order),
                    ));
                    output_order += 1;
                    metadata.push(Quad::new(
                        asset.id(),
                        NamedNode::new_unchecked(
                            "http://purl.org/dc/terms/title",
                        ),
                        Literal::new_simple_literal(format!(
                            "{shown} ({})",
                            if name.ends_with("pdf") { "PDF" } else { "HTML" }
                        )),
                        GraphName::DefaultGraph,
                    ));
                }
                work.push(Arc::new(asset));
            }
        }
        links::PublishedOutput::new(
            output.to_owned(),
            artifacts
                .keys()
                .cloned()
                .chain([GRAPH.to_owned()])
                .collect(),
        )
        .verify_links()
        .await
        .with_context(|| {
            format!("showcase {} publishes broken links", case.id)
        })?;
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
        let archive = output.join(GRAPH);
        total_bytes += async_fs_io::metadata(&archive).await?.len();
        ensure!(
            total_bytes <= SHOWCASE_BYTES,
            "the showcase exceeds {} MiB",
            SHOWCASE_BYTES / (1024 * 1024)
        );
        let archive = PublishedArtifactFile::graph(
            project,
            archive,
            format!("{prefix}documentation.nq"),
            snapshot,
        )?;
        metadata.push(quad(&case.id, "datasetArtifact", archive.id()));
        work.push(Arc::new(archive));
        Ok(BuiltCase {
            work,
            metadata,
            bytes: total_bytes,
            newest_failed: None,
        })
    }
}

pub(super) fn artifact_selection<'a>(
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

fn quad(subject: &NamedNode, field: &str, object: impl Into<Term>) -> Quad {
    Quad::new(
        subject.clone(),
        term(field),
        object,
        GraphName::DefaultGraph,
    )
}
