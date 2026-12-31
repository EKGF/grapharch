//! Repository discovery and Git provenance. Source syntax remains a specialised
//! per-file job.
use {
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::{
        blank_nodes::BlankNodes,
        content_terms::ContentTerms,
        oversized::Oversized,
        source::MAX_RDF_BYTES,
    },
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        SourceRole,
        dataset::identity,
        diagnostic_graph::Observer,
        file_identity::IdentifiedFile,
        network::Network,
        writer::ContributionStream,
    },
    grapharch_rdf_io::rdf::{Head, QuadReader, ReadBounds, SourceSyntax},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
};

mod blob;
mod build_run;
mod cache;
mod code;
mod definitions;
mod documentation;
mod fetched;
mod origin;
mod remote_revision;
pub use {
    definitions::{CommittedDefinitions, DEFINITIONS_PROVENANCE},
    documentation::{documentation_source, remote_documentation},
    origin::RepositoryOrigin,
    reference::{current_commit, referenced_commit},
    remote_revision::RemoteRevision,
};
pub mod hints;
mod provenance;
mod reference;
mod selection;
use fetched::Fetched;
pub use {
    blob::{GitMarkdownFile, PinnedGitBlob},
    code::GitCodeFile,
    selection::{FamilyTargets, TargetSelection},
};

/// A pinned repository scan and the publication targets its hints select.
pub struct DiscoveredRepository {
    pub scan:        RepositoryScan,
    pub project:     String,
    pub targets:     FamilyTargets,
    /// Repository-relative RDF file declaring the project.
    pub definitions: PathBuf,
}

#[derive(Clone)]
pub struct RepositoryScan {
    pub root:       PathBuf,
    pub commit:     String,
    pub files:      Vec<Arc<dyn Collector>>,
    pub provenance: Arc<dyn Collector>,
    revision:       Arc<Revision>,
}

/// Provenance processor of a scanned content revision.
pub const CONTENT_PROVENANCE: &str = "urn:grapharch:git-provenance";

#[derive(Clone)]
struct Revision {
    /// Provenance processor; content and controlling definitions differ, so
    /// one origin observed at two commits keeps two contributions.
    processor:    &'static str,
    project:      String,
    origin:       RepositoryOrigin,
    /// Contribution source: a checkout and a fetched commit of one
    /// repository are two observations.
    source:       String,
    commit:       String,
    history:      Vec<provenance::Commit>,
    tags:         Vec<String>,
    working_tree: bool,
    build_run:    Option<build_run::BuildRun>,
}
impl RepositoryScan {
    /// Project owning this scan's contributions.
    pub fn project(&self) -> &str { &self.revision.project }

    /// What a publication calls the scanned repository.
    pub fn origin(&self) -> &RepositoryOrigin { &self.revision.origin }

    /// Provenance of a clone that holds only the definitions of a
    /// publication, beside a clone of the same repository that holds its
    /// content.
    pub fn definitions_provenance(&self) -> Arc<dyn Collector> {
        let mut revision = self.revision.as_ref().clone();
        revision.processor = DEFINITIONS_PROVENANCE;
        Arc::new(revision)
    }
}

impl Revision {
    /// The file at `path` in this revision, which is the same at every other.
    fn file(&self, path: &str) -> Result<IdentifiedFile> {
        let project = NamedNode::new(&self.project)?;
        Ok(IdentifiedFile {
            iri:  self.origin.scope(&project).file(path),
            path: path.to_owned(),
        })
    }

    fn read(
        project: &str,
        origin: RepositoryOrigin,
        repository: &gix::Repository,
        commit: &gix::Commit<'_>,
        working_tree: bool,
    ) -> Result<Self> {
        Ok(Self {
            processor: CONTENT_PROVENANCE,
            project: project.into(),
            source: if working_tree {
                format!("{origin}#checkout")
            } else {
                origin.to_string()
            },
            origin,
            commit: commit.id.to_string(),
            history: provenance::history(repository, commit)?,
            tags: if working_tree {
                provenance::tags(repository, commit)?
            } else {
                Vec::new()
            },
            working_tree,
            build_run: build_run::BuildRun::from_environment()?,
        })
    }

    fn entity(&self) -> NamedNode { identity("git-commit", &[&self.commit]) }
}

/// Inspect a local clone without cloning or changing its worktree.
pub async fn local_repository(
    root: &Path,
    project: &str,
) -> Result<RepositoryScan> {
    let root = async_fs_io::canonicalize(root).await?;
    let input = root.clone();
    let project = project.to_owned();
    let revision = tokio::task::spawn_blocking(move || -> Result<Revision> {
        let repo = gix::open(&input).context("open local Git clone")?;
        ensure!(
            repo.workdir() == Some(input.as_path()),
            "local repository must name the checkout root"
        );
        let origin = RepositoryOrigin::of_checkout(&repo, &input)?;
        Revision::read(
            &project,
            origin,
            &repo,
            &repo.head_commit()?,
            true,
        )
    })
    .await??;
    Ok(RepositoryScan {
        root,
        commit: revision.commit.clone(),
        files: Vec::new(),
        provenance: Arc::new(revision.clone()),
        revision: Arc::new(revision),
    })
}

/// Discover the enclosing clone while preserving non-Git directory sources.
/// A present but invalid `.git` entry is an error, rather than missing
/// evidence.
pub async fn enclosing_repository(
    source: &Path,
    project: &str,
) -> Result<Option<RepositoryScan>> {
    let mut directory = source;
    loop {
        match async_fs_io::symlink_metadata(directory.join(".git")).await {
            Ok(_) => {
                return Ok(Some(local_repository(directory, project).await?))
            },
            Err(error)
                if error.kind() == Some(std::io::ErrorKind::NotFound) => {},
            Err(error) => return Err(error.into()),
        }
        let Some(parent) = directory.parent() else {
            return Ok(None)
        };
        directory = parent;
    }
}

/// Incrementally fetch one explicit ref into a persistent bare cache. Never
/// checks out files.
pub async fn remote_repository(
    network: &Network,
    url: &str,
    reference: &str,
    cache: &Path,
    project: &str,
) -> Result<RepositoryScan> {
    ensure!(
        !reference.is_empty(),
        "a Git ref or commit is required"
    );
    let (url, reference, cache, project) = (
        url.to_owned(),
        reference.to_owned(),
        cache.to_owned(),
        project.to_owned(),
    );
    let network = network.clone();
    let cache = cache::CacheLease::acquire(&cache, &url).await?;
    async_fs_io::with_blocking_fs(move |filesystem| {
        let result = Fetched::fetch(
            filesystem,
            &network,
            &url,
            &reference,
            cache.path(),
            true,
        )
        .and_then(|fetched| fetched.scan(&project, None));
        cache.finish(filesystem, result)
    })
    .await
}
/// Fetch once and discover upstream-owned publication hints from that pinned
/// tree, resolving the selected targets against the targets they register.
pub async fn remote_publication(
    network: &Network,
    url: &str,
    reference: &str,
    cache: &Path,
    hints_path: Option<&Path>,
    selection: &TargetSelection,
) -> Result<DiscoveredRepository> {
    ensure!(
        !reference.is_empty(),
        "a Git ref or commit is required"
    );
    let (url, reference) = (url.to_owned(), reference.to_owned());
    let network = network.clone();
    let cache = cache::CacheLease::acquire(cache, &url).await?;
    // The fetch owns the lease, so that a cancelled caller cannot release
    // it while the fetch still writes the cache.
    let (cache, fetched) = async_fs_io::with_blocking_fs(move |filesystem| {
        match Fetched::fetch(
            filesystem,
            &network,
            &url,
            &reference,
            cache.path(),
            true,
        ) {
            Ok(fetched) => Ok((cache, Arc::new(fetched))),
            Err(error) => cache.finish(filesystem, Err(error)),
        }
    })
    .await?;
    let discovered = discover(&fetched, hints_path, selection).await;
    async_fs_io::with_blocking_fs(move |filesystem| {
        let result = discovered.and_then(|(hints, targets)| {
            Ok(DiscoveredRepository {
                scan: fetched.scan(&hints.project, Some(&hints.definitions))?,
                project: hints.project,
                definitions: hints.definitions,
                targets,
            })
        });
        cache.finish(filesystem, result)
    })
    .await
}

/// The publication hints of a fetched repository, and the targets
/// `selection` selects among those they register.
async fn discover(
    fetched: &Fetched,
    hints_path: Option<&Path>,
    selection: &TargetSelection,
) -> Result<(hints::PublicationHints, FamilyTargets)> {
    let hints =
        hints::discover(fetched, hints_path)
            .await
            .with_context(|| {
                format!(
                    "discover publication hints from {} at resolved Git \
                     commit {}",
                    fetched.origin(),
                    fetched.commit()
                )
            })?;
    let targets = hints.select(selection).with_context(|| {
        format!(
            "select publication targets of {} at resolved Git commit {}",
            fetched.origin(),
            fetched.commit()
        )
    })?;
    Ok((hints, targets))
}

/// Whether `path` names an RDF file that source discovery collects.
pub fn rdf_source(path: &Path) -> bool { supported(path) }
pub fn supported(path: &Path) -> bool {
    grapharch_rdf_io::rdf::RdfSyntax::discovered(path)
}
fn public_repository_url(repository: &str) -> Result<url::Url> {
    let path = Path::new(repository);
    if path.is_absolute() {
        return url::Url::from_file_path(path)
            .map_err(|_| anyhow::anyhow!("invalid local repository URL"));
    }
    let remote = gix::url::parse(repository)?;
    let mut url = match remote.scheme {
        gix::url::Scheme::Ssh => {
            let mut url = url::Url::parse("ssh://localhost")?;
            url.set_host(remote.host.as_deref())?;
            url.set_port(remote.port)
                .map_err(|_| anyhow::anyhow!("invalid SSH port"))?;
            url.set_path(std::str::from_utf8(&remote.path)?);
            url
        },
        gix::url::Scheme::File => {
            let path = if repository.starts_with("file:") {
                url::Url::parse(repository)?.to_file_path().map_err(|_| {
                    anyhow::anyhow!("invalid file repository URL")
                })?
            } else {
                PathBuf::from(std::str::from_utf8(&remote.path)?)
            };
            url::Url::from_file_path(path)
                .map_err(|_| anyhow::anyhow!("invalid local repository URL"))?
        },
        _ => url::Url::parse(repository)?,
    };
    if url.scheme() != "file" {
        url.set_username("").map_err(|_| {
            anyhow::anyhow!("invalid repository URL user information")
        })?;
        url.set_password(None).map_err(|_| {
            anyhow::anyhow!("invalid repository URL user information")
        })?;
        // Some hosts take an access token as a parameter.
        url.set_query(None);
        url.set_fragment(None);
    }
    Ok(url)
}
/// Physical local endpoint captured during an actual fetch, distinct from
/// formatting the declared repository identity without touching its source.
fn observed_repository_url(
    filesystem: &async_fs_io::BlockingFs,
    repository: &str,
) -> Result<url::Url> {
    let url = public_repository_url(repository)?;
    if url.scheme() != "file" {
        return Ok(url);
    }
    let path = url
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("invalid file repository URL"))?;
    url::Url::from_file_path(filesystem.canonicalize(path)?)
        .map_err(|_| anyhow::anyhow!("invalid observed repository URL"))
}

/// What an RDF file of a repository is to the publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RdfPart {
    /// Data: a GraphArch term in it that counts nowhere is reported, and the
    /// statements that use it are left out.
    Data,
    /// The project's own definitions, which must be right.
    Definitions,
    /// A source of an exact revision, whose statements are all kept for the
    /// check of what that revision may state.
    Exact,
}

struct GitRdfFile {
    pub project:    String,
    pub processor:  String,
    pub file:       IdentifiedFile,
    pub base:       String,
    pub relative:   String,
    pub repository: PathBuf,
    pub blob:       gix::hash::ObjectId,
    pub revision:   Revision,
    /// Retain the exact source text for an RDF renderer target.
    pub retain:     bool,
    pub part:       RdfPart,
}
#[async_trait]
impl Collector for GitRdfFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    self.file.iri.as_str(),
            describes: Described::Pinned(self.file.clone()),
        })
    }

    fn role(&self) -> SourceRole {
        match self.part {
            RdfPart::Definitions => SourceRole::Definition,
            RdfPart::Data | RdfPart::Exact => SourceRole::Content,
        }
    }

    fn states_rdf(&self) -> bool { true }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (path, id) = (self.repository.clone(), self.blob);
        let read = tokio::task::spawn_blocking(move || -> Result<_> {
            let repo = gix::open(path)?;
            let header = repo.find_header(id)?;
            if let Some(oversized) = Oversized::of(header.size()) {
                return Ok(Err(oversized));
            }
            let mut object = repo.find_object(id)?;
            ensure!(
                object.kind == gix::objs::Kind::Blob,
                "expected Git blob"
            );
            ensure!(
                object.data.len() as u64 <= MAX_RDF_BYTES,
                "Git RDF blob exceeds byte budget"
            );
            Ok(Ok(std::mem::take(&mut object.data)))
        })
        .await??;
        let revision = format!(
            "git-rdf-v2:{}:{}",
            self.revision.commit, self.blob
        );
        let bytes = match read {
            Ok(bytes) => bytes,
            Err(oversized) => {
                oversized
                    .report(stream, self.identity()?, &self.relative)
                    .await?;
                return Ok(format!("{revision}:skipped"));
            },
        };
        let Some(SourceSyntax::Rdf(format)) = SourceSyntax::detect(
            Path::new(&self.relative),
            &Head::from_bytes(&bytes),
        ) else {
            anyhow::bail!("unsupported RDF blob format: {}", self.relative)
        };
        let mut blanks = BlankNodes::new(
            &self.project,
            &self.processor,
            self.file.iri.as_str(),
            &revision,
        );
        if self.retain {
            let text = std::str::from_utf8(&bytes)
                .context("a published RDF source must be UTF-8 text")?;
            let retained = grapharch_core::rdf_target::SourceText::new(
                text.to_owned(),
                format.media_type(),
                &self.base,
            )?;
            for quad in retained.quads(&NamedNode::new(&self.processor)?) {
                stream.write(quad).await?;
            }
        }
        let mut parser = QuadReader::new(
            bytes.as_slice(),
            format,
            &self.base,
            ReadBounds::for_document(
                std::num::NonZeroUsize::new(MAX_RDF_BYTES as usize)
                    .context("the RDF byte limit is positive")?,
            ),
        )?;
        let mut modules =
            grapharch_collector_support::module_hints::ModuleHints::default();
        let mut terms = ContentTerms::new(
            Observer {
                project:   &self.project,
                processor: &self.processor,
                source:    self.file.iri.as_str(),
            },
            SourceRole::Content,
        )
        .in_file(&self.base);
        while let Some(quad) = parser.next_quad().await? {
            if self.part == RdfPart::Data &&
                !terms.accepts(stream, &quad).await?
            {
                continue;
            }
            let quad = blanks.normalize(quad);
            modules.observe(&quad)?;
            stream.write(quad).await?;
        }
        terms.finish(stream).await?;
        for quad in modules.finish()? {
            stream.write(quad).await?;
        }
        stream
            .write(Quad::new(
                NamedNode::new(self.file.iri.as_str())?,
                NamedNode::new("http://www.w3.org/ns/prov#wasDerivedFrom")?,
                self.revision.entity(),
                GraphName::DefaultGraph,
            ))
            .await?;
        stream
            .write(Quad::new(
                NamedNode::new(self.file.iri.as_str())?,
                NamedNode::new("http://www.w3.org/ns/prov#atLocation")?,
                NamedNode::new(&self.base)?,
                GraphName::DefaultGraph,
            ))
            .await?;
        Ok(revision)
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn file_repository_url_identity_survives_source_removal()
    -> anyhow::Result<()> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        let path = root.path().join("repository with spaces");
        async_fs_io::ensure_dir(&path).await?;
        let expected = url::Url::from_file_path(&path).unwrap();
        root.remove().await?;
        for input in [path.to_str().unwrap(), expected.as_str()] {
            assert_eq!(super::public_repository_url(input)?, expected);
        }
        Ok(())
    }

    #[test]
    fn file_repository_urls_preserve_spaces_and_native_path_identity()
    -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("a repository with spaces");
        std::fs::create_dir(&path)?;
        let url = url::Url::from_directory_path(&path).unwrap();
        let public = super::public_repository_url(url.as_str())?;
        assert_eq!(
            public.to_file_path().unwrap().canonicalize()?,
            path.canonicalize()?
        );
        Ok(())
    }

    #[test]
    fn absolute_native_repository_paths_are_not_parsed_as_git_urls()
    -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let native = root.path().canonicalize()?;
        let public = super::public_repository_url(native.to_str().unwrap())?;
        assert_eq!(
            public.to_file_path().unwrap().canonicalize()?,
            native
        );
        Ok(())
    }
}
