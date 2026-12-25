//! One Git revision fetched into the bare cache: its RDF blobs, read one at
//! a time, and the scan that collects them.
use {
    super::{
        GitRdfFile,
        RepositoryScan,
        Revision,
        blob_url,
        observed_repository_url,
        supported,
    },
    anyhow::{Context, Result, ensure},
    grapharch_collector_support::{
        oversized::Oversized,
        source::MAX_RDF_BYTES,
    },
    grapharch_core::{Collector, dataset::identity},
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
    url:        String,
    path:       PathBuf,
    repository: gix::ThreadSafeRepository,
    /// The public, credential-free origin.
    origin:     String,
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
    /// RDF blobs when `discover_rdf`.
    pub(super) fn fetch(
        filesystem: &async_fs_io::BlockingFs,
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
            outcome.ref_map.remote_refs.len() <= MAX_ENTRIES,
            "Git reference discovery exceeds limit"
        );
        for reference in &outcome.ref_map.remote_refs {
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
            url: url.to_owned(),
            path: path.to_owned(),
            repository: repo.clone().into_sync(),
            origin: observed.to_string(),
            commit,
            entries,
            tags,
            reused,
        })
    }

    pub(super) fn origin(&self) -> &str { &self.origin }

    pub(super) fn commit(&self) -> gix::hash::ObjectId { self.commit }

    /// The repository-relative path and object of every RDF blob.
    pub(super) fn entries(&self) -> &[(String, gix::hash::ObjectId)] {
        &self.entries
    }

    /// The public URL of the RDF blob at `relative`.
    pub(super) fn blob_url(&self, relative: &str) -> Result<String> {
        blob_url(&self.url, &self.commit.to_string(), relative)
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
    pub(super) fn scan(&self, project: &str) -> Result<RepositoryScan> {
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
                source:     identity("git-file", &[&self.url, relative])
                    .into_string(),
                base:       self.blob_url(relative)?,
                relative:   relative.clone(),
                repository: self.path.clone(),
                blob:       *blob,
                revision:   revision.clone(),
                retain:     false,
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
