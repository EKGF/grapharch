//! One revision of a remote repository, checked out as Git itself does it: a
//! build then reads it like any other clone. Nothing of the repository is
//! executed.
use {
    super::{Context, Fetched, Network, Path, PathBuf, Result, cache, ensure},
    async_fs_io::BlockingFs,
    gix::{index::entry::Mode, worktree::stack::state::attributes::Source},
    std::sync::atomic::AtomicBool,
};

/// The most files, and bytes of files, of one checkout.
const MAX_FILES: usize = 100_000;
const MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// A revision whose objects are in the cache.
pub struct RemoteRevision {
    /// The bare repository of the cache.
    cache:  PathBuf,
    url:    String,
    commit: gix::hash::ObjectId,
}

impl RemoteRevision {
    /// Fetch `reference` of the repository at `url`: a branch, a commit or
    /// `HEAD`.
    pub async fn fetch(
        network: &Network,
        url: &str,
        reference: &str,
        cache: &Path,
    ) -> Result<Self> {
        ensure!(
            !reference.is_empty(),
            "a Git ref or commit is required"
        );
        ensure!(
            !url.chars().any(char::is_control),
            "the URL of a repository has no control characters"
        );
        let (network, url, reference) = (
            network.clone(),
            url.to_owned(),
            reference.to_owned(),
        );
        let cache = cache::CacheLease::acquire(cache, &url).await?;
        async_fs_io::with_blocking_fs(move |filesystem| {
            let path = cache.path().to_owned();
            let result = Fetched::fetch(
                filesystem, &network, &url, &reference, &path, false,
            )
            .map(|fetched| Self { cache: path, url, commit: fetched.commit() });
            cache.finish(filesystem, result)
        })
        .await
    }

    /// The full identifier of the commit.
    pub fn commit(&self) -> String { self.commit.to_string() }

    /// Check the commit out in `directory`, which is empty: a clone without a
    /// branch, whose `origin` is the remote repository. Its objects stay in
    /// the cache.
    pub async fn check_out(&self, directory: &Path) -> Result<()> {
        let checkout = Checkout {
            cache:     self.cache.clone(),
            url:       self.url.clone(),
            commit:    self.commit,
            directory: directory.to_owned(),
        };
        async_fs_io::with_blocking_fs(move |filesystem| {
            checkout
                .write(filesystem)
                .with_context(|| format!("check out {}", checkout.commit))
        })
        .await
    }
}

/// The work of one checkout, away from the async workers.
struct Checkout {
    cache:     PathBuf,
    url:       String,
    commit:    gix::hash::ObjectId,
    directory: PathBuf,
}

impl Checkout {
    fn write(&self, filesystem: &BlockingFs) -> Result<()> {
        gix::init(&self.directory)?;
        self.configure(filesystem)?;
        // The settings of this machine, such as a filter program for the
        // files that a repository selects, do not take part.
        let repository =
            gix::open_opts(&self.directory, gix::open::Options::isolated())?;
        let tree = repository.find_commit(self.commit)?.tree_id()?;
        let mut index = repository.index_from_tree(&tree)?;
        Self::check_size(&repository, &index)?;
        let mut options = repository.checkout_options(Source::IdMapping)?;
        options.destination_is_initially_empty = true;
        gix::worktree::state::checkout(
            &mut index,
            &self.directory,
            repository.objects.clone().into_arc()?,
            &gix::progress::Discard,
            &gix::progress::Discard,
            &AtomicBool::new(false),
            options,
        )?;
        self.check_links(filesystem, &index)?;
        index.write(Default::default(), Default::default())?;
        Ok(())
    }

    /// Name the commit, the remote repository and where the objects are.
    fn configure(&self, filesystem: &BlockingFs) -> Result<()> {
        let git = self.directory.join(".git");
        let objects = filesystem.canonicalize(self.cache.join("objects"))?;
        let objects = objects
            .to_str()
            .context("the path of the Git cache must be UTF-8")?;
        filesystem.ensure_dir(git.join("objects/info"))?;
        filesystem.write_bytes(
            git.join("objects/info/alternates"),
            format!("{objects}\n").as_bytes(),
        )?;
        filesystem.write_bytes(
            git.join("HEAD"),
            format!("{}\n", self.commit).as_bytes(),
        )?;
        let settings = git.join("config");
        let created = filesystem.read_string_bounded(&settings, 64 * 1024)?;
        let url = self.url.replace('\\', "\\\\").replace('"', "\\\"");
        filesystem.write_bytes(
            &settings,
            format!(
                "{created}[remote \"origin\"]\n\turl = \"{url}\"\n\tfetch = \
                 +refs/heads/*:refs/remotes/origin/*\n"
            )
            .as_bytes(),
        )?;
        Ok(())
    }

    fn check_size(
        repository: &gix::Repository,
        index: &gix::index::File,
    ) -> Result<()> {
        ensure!(
            index.entries().len() <= MAX_FILES,
            "the repository has more than {MAX_FILES} files"
        );
        let mut bytes = 0;
        for entry in index.entries() {
            // The commit of a submodule is in another repository.
            if entry.mode != Mode::COMMIT {
                bytes += repository.find_header(entry.id)?.size();
            }
            ensure!(
                bytes <= MAX_BYTES,
                "the files of the repository exceed {} MiB",
                MAX_BYTES / (1024 * 1024)
            );
        }
        Ok(())
    }

    /// A link that leads out of the checkout would publish a file of this
    /// machine.
    fn check_links(
        &self,
        filesystem: &BlockingFs,
        index: &gix::index::File,
    ) -> Result<()> {
        let root = filesystem.canonicalize(&self.directory)?;
        for entry in index
            .entries()
            .iter()
            .filter(|entry| entry.mode == Mode::SYMLINK)
        {
            let link = std::str::from_utf8(entry.path(index))?;
            // One that leads nowhere publishes nothing.
            if let Ok(target) = filesystem.canonicalize(root.join(link)) {
                ensure!(
                    target.starts_with(&root),
                    "the symbolic link {link} leads out of the repository"
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
