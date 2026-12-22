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
        sync::{Arc, atomic::AtomicBool},
    },
};

mod blob;
mod build_run;
mod cache;
mod code;
mod definitions;
mod documentation;
pub use {
    definitions::{CommittedDefinitions, DEFINITIONS_PROVENANCE},
    documentation::{documentation_source, remote_documentation},
};
pub mod hints;
mod provenance;
mod selection;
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
        let result = scan_remote_selected(
            filesystem,
            &url,
            &reference,
            cache.path(),
            Some(&project),
            None,
            true,
        )
        .map(|(scan, _)| scan);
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
    let (url, reference, cache, hints_path) = (
        url.to_owned(),
        reference.to_owned(),
        cache.to_owned(),
        hints_path.map(Path::to_owned),
    );
    let selection = selection.clone();
    let cache = cache::CacheLease::acquire(&cache, &url).await?;
    async_fs_io::with_blocking_fs(move |filesystem| {
        let result = scan_remote_selected(
            filesystem,
            &url,
            &reference,
            cache.path(),
            None,
            hints_path.as_deref(),
            true,
        );
        let (scan, hints) = cache.finish(filesystem, result)?;
        let hints = hints.ok_or_else(|| {
            anyhow::anyhow!(
                "publication hint discovery did not return identities"
            )
        })?;
        let origin = scan.provenance.identity()?.source.to_owned();
        let targets = hints.select(&selection).with_context(|| {
            format!(
                "select publication targets of {origin} at resolved Git \
                 commit {}",
                scan.commit
            )
        })?;
        Ok(DiscoveredRepository {
            scan,
            project: hints.project,
            definitions: hints.definitions,
            targets,
        })
    })
    .await
}
fn scan_remote_selected(
    filesystem: &async_fs_io::BlockingFs,
    url: &str,
    reference: &str,
    path: &Path,
    project: Option<&str>,
    hints_path: Option<&Path>,
    discover_rdf: bool,
) -> Result<(RepositoryScan, Option<hints::PublicationHints>)> {
    let observed = observed_repository_url(filesystem, url)?;
    let fetch_url = if observed.scheme() == "file" {
        observed.as_str()
    } else {
        url
    };
    let reused = filesystem.try_exists(path)?;
    let repo = if reused {
        gix::open(path)?
    } else {
        gix::init_bare(path)?
    };
    ensure!(repo.is_bare(), "Git cache must be bare");
    let source = if reference == "HEAD" ||
        reference.starts_with("refs/") ||
        gix::hash::ObjectId::from_hex(reference.as_bytes()).is_ok()
    {
        reference.to_owned()
    } else {
        format!("refs/heads/{reference}")
    };
    let spec = format!("+{source}:refs/grapharch/source");
    let remote = repo
        .remote_at(fetch_url)?
        .with_fetch_tags(gix::remote::fetch::Tags::Included)
        .with_refspecs([spec.as_str()], gix::remote::Direction::Fetch)?;
    let outcome = remote
        .connect(gix::remote::Direction::Fetch)?
        .prepare_fetch(gix::progress::Discard, Default::default())?
        .receive(gix::progress::Discard, &AtomicBool::new(false))
        .context("fetch repository revision into bare cache")?;
    let commit = repo
        .find_reference("refs/grapharch/source")?
        .peel_to_commit()?;
    let mut pending = if discover_rdf {
        vec![(String::new(), commit.tree_id()?.detach())]
    } else {
        Vec::new()
    };
    let mut entries = Vec::new();
    let mut count = 0;
    while let Some((prefix, id)) = pending.pop() {
        let tree = repo.find_object(id)?.try_into_tree()?;
        for entry in tree.iter() {
            let entry = entry?;
            count += 1;
            ensure!(
                count <= 100_000,
                "repository exceeds 100000-entry budget"
            );
            let name = std::str::from_utf8(entry.filename())?;
            if name.starts_with('.') || name.starts_with('_') {
                continue;
            }
            let relative = format!("{prefix}{name}");
            match entry.mode().kind() {
                gix::objs::tree::EntryKind::Tree => {
                    pending.push((format!("{relative}/"), entry.object_id()))
                },
                gix::objs::tree::EntryKind::Blob |
                gix::objs::tree::EntryKind::BlobExecutable
                    if supported(Path::new(&relative)) =>
                {
                    ensure!(
                        entries.len() < 4096,
                        "repository exceeds 4096 RDF-source budget"
                    );
                    entries.push((relative, entry.object_id()));
                },
                gix::objs::tree::EntryKind::Link
                    if supported(Path::new(&relative)) =>
                {
                    anyhow::bail!(
                        "RDF repository sources cannot be symlinks: {relative}"
                    )
                },
                gix::objs::tree::EntryKind::Commit => {
                    anyhow::bail!(
                        "submodule requires a separately configured \
                         repository: {relative}"
                    )
                },
                _ => {},
            }
        }
    }
    ensure!(
        !discover_rdf || !entries.is_empty(),
        "repository contains no supported RDF files"
    );
    let public_origin = observed.to_string();
    let discovered = if project.is_none() {
        Some(
            hints::discover(
                &repo,
                url,
                &commit.id.to_string(),
                &entries,
                hints_path,
            )
            .with_context(|| {
                format!(
                    "discover publication hints from {public_origin} at \
                     resolved Git commit {}",
                    commit.id
                )
            })?,
        )
    } else {
        None
    };
    let project = project
        .or_else(|| discovered.as_ref().map(|hints| hints.project.as_str()))
        .ok_or_else(|| anyhow::anyhow!("repository project is required"))?;
    let mut revision =
        Revision::read(project, public_origin, &repo, &commit, false)?;
    // Use this fetch's advertisement, never tags left behind in the cache.
    revision.tags.clear();
    ensure!(
        outcome.ref_map.remote_refs.len() <= 100_000,
        "Git reference discovery exceeds limit"
    );
    for reference in &outcome.ref_map.remote_refs {
        let (name, direct, peeled) = reference.unpack();
        if let Some(name) = name.strip_prefix(b"refs/tags/") &&
            peeled.or(direct) == Some(commit.id.as_ref())
        {
            ensure!(
                revision.tags.len() < 64,
                "Git commit exceeds tag limit"
            );
            revision.tags.push(std::str::from_utf8(name)?.to_owned());
        }
    }
    revision.tags.sort();
    let mut files: Vec<Arc<dyn Collector>> = Vec::with_capacity(entries.len());
    for (relative, blob) in entries {
        let base = blob_url(url, &revision.commit, &relative)?;
        let source = identity("git-file", &[url, &relative]).into_string();
        files.push(Arc::new(GitRdfFile {
            project: project.into(),
            processor: identity("family-source", &[project, &relative])
                .into_string(),
            source,
            base,
            relative,
            repository: path.to_owned(),
            blob,
            revision: revision.clone(),
            retain: false,
        }));
    }
    tracing::info!(commit=%revision.commit, files=files.len(), cache_reused=reused, "Git repository pinned");
    Ok((
        RepositoryScan {
            root: path.to_owned(),
            commit: revision.commit.clone(),
            files,
            provenance: Arc::new(revision.clone()),
            revision: Arc::new(revision),
        },
        discovered,
    ))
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
