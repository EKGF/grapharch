//! Repository discovery and Git provenance. Source syntax remains a specialised
//! per-file job.
use {
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::{
        blank_nodes::BlankNodes,
        oversized::Oversized,
        source::MAX_RDF_BYTES,
    },
    grapharch_core::{
        Collector,
        SourceIdentity,
        dataset::identity,
        rdf_codec::{Head, QuadReader, ReadBounds, SourceSyntax},
        writer::ContributionStream,
    },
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
pub use {
    definitions::{CommittedDefinitions, DEFINITIONS_PROVENANCE},
    documentation::{documentation_source, remote_documentation},
};
pub mod hints;
mod provenance;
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
    processor:      &'static str,
    project:        String,
    origin:         String,
    commit:         String,
    history:        Vec<provenance::Commit>,
    tags:           Vec<String>,
    local_location: Option<String>,
    working_tree:   bool,
    build_run:      Option<build_run::BuildRun>,
}
impl RepositoryScan {
    /// Project owning this scan's contributions.
    pub fn project(&self) -> &str { &self.revision.project }

    /// Public, credential-free origin of the scanned repository.
    pub fn origin(&self) -> &str { &self.revision.origin }
}

impl Revision {
    fn read(
        project: &str,
        origin: String,
        repository: &gix::Repository,
        commit: &gix::Commit<'_>,
        working_tree: bool,
    ) -> Result<Self> {
        Ok(Self {
            processor: CONTENT_PROVENANCE,
            project: project.into(),
            origin,
            commit: commit.id.to_string(),
            history: provenance::history(repository, commit)?,
            tags: if working_tree {
                provenance::tags(repository, commit)?
            } else {
                Vec::new()
            },
            local_location: None,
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
        let location = checkout_location(&input)?;
        let origin = origin_url(&repo, &input)?;
        let mut revision = Revision::read(
            &project,
            origin,
            &repo,
            &repo.head_commit()?,
            true,
        )?;
        revision.local_location = Some(location);
        Ok(revision)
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

/// Pin a local clone's current commit, or the commit of `reference` (a
/// branch, tag or `origin/` remote branch), reading content only from its
/// object database: uncommitted working-tree changes are never included.
pub async fn local_commit(
    root: &Path,
    project: &str,
    reference: Option<&str>,
) -> Result<RepositoryScan> {
    let root = async_fs_io::canonicalize(root).await?;
    let input = root.clone();
    let project = project.to_owned();
    let reference = reference.map(str::to_owned);
    let revision = tokio::task::spawn_blocking(move || -> Result<Revision> {
        let repo = gix::open(&input).context("open local Git clone")?;
        ensure!(
            repo.workdir() == Some(input.as_path()),
            "local repository must name the checkout root"
        );
        let origin = origin_url(&repo, &input)?;
        let commit = match &reference {
            None => repo.head_commit()?,
            Some(reference) => {
                let found = repo
                    .rev_parse_single(reference.as_str())
                    .or_else(|_| {
                        repo.rev_parse_single(
                            format!("origin/{reference}").as_str(),
                        )
                    })
                    .with_context(|| {
                        format!(
                            "the Git reference {reference} does not exist in \
                             {}; fetch it first",
                            input.display()
                        )
                    })?;
                found.object()?.peel_to_commit()?
            },
        };
        Revision::read(&project, origin, &repo, &commit, false)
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

fn checkout_location(root: &Path) -> Result<String> {
    Ok(url::Url::from_directory_path(root)
        .map_err(|_| anyhow::anyhow!("invalid checkout URL"))?
        .to_string())
}

/// Public identity of a checkout: its sanitized `origin` fetch URL, else the
/// checkout location itself.
fn origin_url(repo: &gix::Repository, root: &Path) -> Result<String> {
    let Some(remote) = repo.try_find_remote("origin") else {
        return checkout_location(root);
    };
    let remote = remote?;
    let url = remote
        .url(gix::remote::Direction::Fetch)
        .context("origin remote has no fetch URL")?;
    let configured = url.to_string();
    let public = if url.scheme == gix::url::Scheme::File &&
        !configured.starts_with("file:")
    {
        let path =
            lexically_normal(&root.join(std::str::from_utf8(&url.path)?));
        public_repository_url(
            path.to_str().context("local Git origin is not UTF-8")?,
        )?
    } else {
        public_repository_url(&configured)?
    };
    Ok(public.to_string())
}

/// `path` with `.` and `..` resolved by its components alone, without
/// reading the filesystem: a relative origin names its repository from the
/// checkout, not through it.
fn lexically_normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {},
            std::path::Component::ParentDir => {
                if !normal.pop() {
                    normal.push(component);
                }
            },
            other => normal.push(other),
        }
    }
    normal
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
    let cache = cache::CacheLease::acquire(&cache, &url).await?;
    async_fs_io::with_blocking_fs(move |filesystem| {
        let result =
            Fetched::fetch(filesystem, &url, &reference, cache.path(), true)
                .and_then(|fetched| fetched.scan(&project));
        cache.finish(filesystem, result)
    })
    .await
}
/// Fetch once and discover upstream-owned publication hints from that pinned
/// tree, resolving the selected targets against the targets they register.
pub async fn remote_publication(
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
    let cache = cache::CacheLease::acquire(cache, &url).await?;
    // The fetch owns the lease, so that a cancelled caller cannot release
    // it while the fetch still writes the cache.
    let (cache, fetched) = async_fs_io::with_blocking_fs(move |filesystem| {
        match Fetched::fetch(filesystem, &url, &reference, cache.path(), true) {
            Ok(fetched) => Ok((cache, Arc::new(fetched))),
            Err(error) => cache.finish(filesystem, Err(error)),
        }
    })
    .await?;
    let discovered = discover(&fetched, hints_path, selection).await;
    async_fs_io::with_blocking_fs(move |filesystem| {
        let result = discovered.and_then(|(hints, targets)| {
            Ok(DiscoveredRepository {
                scan: fetched.scan(&hints.project)?,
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
    grapharch_core::rdf_codec::RdfSyntax::discovered(path)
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

fn blob_url(repository: &str, commit: &str, path: &str) -> Result<String> {
    let mut base = public_repository_url(repository)?;
    if base.host_str() == Some("github.com") {
        let path = base.path().to_owned();
        base = url::Url::parse("https://raw.githubusercontent.com")?;
        base.set_path(&path);
    }
    let root = base
        .path()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_owned();
    base.set_path(&root);
    {
        let mut segments = base.path_segments_mut().map_err(|_| {
            anyhow::anyhow!("repository must have a hierarchical URL")
        })?;
        segments.push(commit);
        for part in path.split('/') {
            segments.push(part);
        }
    }
    Ok(base.into())
}
struct GitRdfFile {
    pub project:    String,
    pub processor:  String,
    pub source:     String,
    pub base:       String,
    pub relative:   String,
    pub repository: PathBuf,
    pub blob:       gix::hash::ObjectId,
    pub revision:   Revision,
    /// Retain the exact source text for an RDF renderer target.
    pub retain:     bool,
}
#[async_trait]
impl Collector for GitRdfFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.source,
        })
    }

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
            &self.source,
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
        while let Some(quad) = parser.next_quad().await? {
            let quad = blanks.normalize(quad);
            modules.observe(&quad)?;
            stream.write(quad).await?;
        }
        for quad in modules.finish()? {
            stream.write(quad).await?;
        }
        stream
            .write(Quad::new(
                NamedNode::new(&self.source)?,
                NamedNode::new("http://www.w3.org/ns/prov#wasDerivedFrom")?,
                self.revision.entity(),
                GraphName::DefaultGraph,
            ))
            .await?;
        stream
            .write(Quad::new(
                NamedNode::new(&self.source)?,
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

    #[test]
    fn git_source_urls_support_scp_syntax_without_exposing_credentials()
    -> anyhow::Result<()> {
        assert_eq!(super::blob_url("git@github.com:EKGF/ekg-ontologies.git", "abc123", "folder/a b.ttl")?, "https://raw.githubusercontent.com/EKGF/ekg-ontologies/abc123/folder/a%20b.ttl");
        let url = super::blob_url(
            "https://secret:token@github.com/EKGF/ekg-ontologies.git",
            "abc123",
            "ontology.ttl",
        )?;
        assert!(!url.contains("secret") && !url.contains("token"));
        Ok(())
    }
}
