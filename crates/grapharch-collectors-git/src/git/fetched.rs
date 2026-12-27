//! One Git revision fetched into the bare cache: its RDF blobs, read one at
//! a time, and the scan that collects them.
use {
    super::{
        GitRdfFile,
        RdfPart,
        RepositoryOrigin,
        RepositoryScan,
        Revision,
        observed_repository_url,
        supported,
    },
    anyhow::{Context, Result, ensure},
    grapharch_collector_support::{
        oversized::Oversized,
        source::MAX_RDF_BYTES,
    },
    grapharch_core::{
        Collector,
        dataset::identity,
        network::{Network, NetworkError},
    },
    sha2::{Digest, Sha256},
    std::{
        path::{Path, PathBuf},
        sync::{Arc, atomic::AtomicBool},
    },
};

/// The most entries, RDF sources and tags read from one repository.
const MAX_ENTRIES: usize = 100_000;
const MAX_SOURCES: usize = 4096;
const MAX_TAGS: usize = 64;

/// A repository revision whose objects are in the cache.
pub(super) struct Fetched {
    path:       PathBuf,
    repository: gix::ThreadSafeRepository,
    /// What a publication calls the repository.
    origin:     RepositoryOrigin,
    commit:     gix::hash::ObjectId,
    /// The RDF blobs of the revision's tree.
    // bounded: MAX_SOURCES.
    entries: Vec<(String, gix::hash::ObjectId)>,
    /// The tags this fetch advertised for the commit, never tags left
    /// behind in the cache.
    // bounded: MAX_TAGS.
    tags: Vec<String>,
    reused:     bool,
}

impl Fetched {
    /// Fetch `reference` of `url` into the bare cache at `path`, finding its
    /// RDF blobs when `discover_rdf`. An offline build reads what an earlier
    /// fetch of the same reference left in the cache; a repository of this
    /// machine is fetched all the same.
    pub(super) fn fetch(
        filesystem: &async_fs_io::BlockingFs,
        network: &Network,
        url: &str,
        reference: &str,
        path: &Path,
        discover_rdf: bool,
    ) -> Result<Self> {
        let observed = observed_repository_url(filesystem, url)?;
        let fetch_url = if observed.scheme() == "file" {
            observed.as_str()
        } else {
            url
        };
        let reused = filesystem.try_exists(path)?;
        let permitted = match observed.scheme() {
            "file" => Ok(()),
            _ => network.permit(&observed),
        };
        let permitted = match permitted {
            Err(NetworkError::Offline(url)) if reused => {
                Err(NetworkError::Offline(url))
            },
            refused_or_permitted => Ok(refused_or_permitted?),
        };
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
        // bounded: MAX_ENTRIES advertised references, checked below.
        let mut advertised = Vec::new();
        let commit = match permitted {
            Ok(()) => {
                let spec = format!("+{source}:refs/grapharch/source");
                let remote = repo
                    .remote_at(fetch_url)?
                    .with_fetch_tags(gix::remote::fetch::Tags::Included)
                    .with_refspecs(
                        [spec.as_str()],
                        gix::remote::Direction::Fetch,
                    )?;
                let outcome = remote
                    .connect(gix::remote::Direction::Fetch)?
                    .prepare_fetch(gix::progress::Discard, Default::default())?
                    .receive(gix::progress::Discard, &AtomicBool::new(false))
                    .context("fetch repository revision into bare cache")?;
                advertised = outcome.ref_map.remote_refs;
                let commit = repo
                    .find_reference("refs/grapharch/source")?
                    .peel_to_commit()?;
                repo.reference(
                    Self::kept_reference(&source),
                    commit.id,
                    gix::refs::transaction::PreviousValue::Any,
                    "kept for offline builds",
                )?;
                commit
            },
            Err(refused) => Self::kept(&repo, &source).ok_or(refused)?,
        };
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
                    count <= MAX_ENTRIES,
                    "repository exceeds {MAX_ENTRIES}-entry budget"
                );
                let name = std::str::from_utf8(entry.filename())?;
                if name.starts_with('.') || name.starts_with('_') {
                    continue;
                }
                let relative = format!("{prefix}{name}");
                match entry.mode().kind() {
                    gix::objs::tree::EntryKind::Tree => {
                        pending
                            .push((format!("{relative}/"), entry.object_id()))
                    },
                    gix::objs::tree::EntryKind::Blob |
                    gix::objs::tree::EntryKind::BlobExecutable
                        if supported(Path::new(&relative)) =>
                    {
                        ensure!(
                            entries.len() < MAX_SOURCES,
                            "repository exceeds {MAX_SOURCES} RDF-source \
                             budget"
                        );
                        entries.push((relative, entry.object_id()));
                    },
                    gix::objs::tree::EntryKind::Link
                        if supported(Path::new(&relative)) =>
                    {
                        anyhow::bail!(
                            "RDF repository sources cannot be symlinks: \
                             {relative}"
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
        let mut tags = Vec::new();
        ensure!(
            advertised.len() <= MAX_ENTRIES,
            "Git reference discovery exceeds limit"
        );
        for reference in &advertised {
            let (name, direct, peeled) = reference.unpack();
            if let Some(name) = name.strip_prefix(b"refs/tags/") &&
                peeled.or(direct) == Some(commit.id.as_ref())
            {
                ensure!(
                    tags.len() < MAX_TAGS,
                    "Git commit exceeds tag limit"
                );
                tags.push(std::str::from_utf8(name)?.to_owned());
            }
        }
        tags.sort();
        let commit = commit.id;
        Ok(Self {
            path: path.to_owned(),
            repository: repo.clone().into_sync(),
            origin: RepositoryOrigin::of(observed.as_str())?,
            commit,
            entries,
            tags,
            reused,
        })
    }

    /// The cache's own name for what `source` was when last fetched.
    fn kept_reference(source: &str) -> String {
        format!(
            "refs/grapharch/kept/{}",
            hex::encode(Sha256::digest(source.as_bytes()))
        )
    }

    /// The commit that an earlier fetch of `source` left in the cache.
    fn kept<'a>(
        repo: &'a gix::Repository,
        source: &str,
    ) -> Option<gix::Commit<'a>> {
        if let Ok(mut reference) =
            repo.find_reference(Self::kept_reference(source).as_str())
        {
            return reference.peel_to_commit().ok();
        }
        // A commit names itself, whichever reference brought it.
        let id = gix::hash::ObjectId::from_hex(source.as_bytes()).ok()?;
        repo.find_commit(id).ok()
    }

    pub(super) fn origin(&self) -> &RepositoryOrigin { &self.origin }

    pub(super) fn commit(&self) -> gix::hash::ObjectId { self.commit }

    /// The repository-relative path and object of every RDF blob.
    pub(super) fn entries(&self) -> &[(String, gix::hash::ObjectId)] {
        &self.entries
    }

    /// The public URL of the RDF blob at `relative`.
    pub(super) fn blob_url(&self, relative: &str) -> Result<String> {
        self.origin.blob_url(&self.commit.to_string(), relative)
    }

    /// The bytes of one RDF blob, unless it exceeds the RDF byte limit.
    pub(super) async fn blob(
        &self,
        id: gix::hash::ObjectId,
    ) -> Result<Result<Vec<u8>, Oversized>> {
        let repository = self.repository.clone();
        async_fs_io::with_blocking_fs(move |_| {
            let repository = repository.to_thread_local();
            let size = repository.find_header(id)?.size();
            if let Some(oversized) = Oversized::of(size) {
                return Ok(Err(oversized));
            }
            let mut object = repository.find_object(id)?;
            ensure!(
                object.data.len() as u64 <= MAX_RDF_BYTES,
                "Git RDF blob exceeds byte budget"
            );
            Ok(Ok(std::mem::take(&mut object.data)))
        })
        .await
    }

    /// The collectors and provenance of the revision, owned by `project`.
    /// Its RDF files are data, except the one at `definitions`, which defines
    /// the project.
    pub(super) fn scan(
        &self,
        project: &str,
        definitions: Option<&Path>,
    ) -> Result<RepositoryScan> {
        let repo = self.repository.to_thread_local();
        let commit = repo.find_commit(self.commit)?;
        let mut revision = Revision::read(
            project,
            self.origin.clone(),
            &repo,
            &commit,
            false,
        )?;
        revision.tags.clone_from(&self.tags);
        let mut files: Vec<Arc<dyn Collector>> =
            Vec::with_capacity(self.entries.len());
        for (relative, blob) in &self.entries {
            files.push(Arc::new(GitRdfFile {
                project:    project.into(),
                processor:  identity("family-source", &[project, relative])
                    .into_string(),
                source:     self.origin.file(relative).into_string(),
                base:       self.blob_url(relative)?,
                relative:   relative.clone(),
                repository: self.path.clone(),
                blob:       *blob,
                revision:   revision.clone(),
                retain:     false,
                part:       if definitions == Some(Path::new(relative)) {
                    RdfPart::Definitions
                } else {
                    RdfPart::Data
                },
            }));
        }
        tracing::info!(commit=%revision.commit, files=files.len(), cache_reused=self.reused, "Git repository pinned");
        Ok(RepositoryScan {
            root: self.path.clone(),
            commit: revision.commit.clone(),
            files,
            provenance: Arc::new(revision.clone()),
            revision: Arc::new(revision),
        })
    }
}
