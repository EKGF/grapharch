//! The exact commit that a Git reference names: read from the clone, or
//! fetched from its origin when the clone does not have it.
use {
    super::*,
    grapharch_core::{network::NetworkError, repository::forge::GitRef},
};

/// Pin a local clone's current commit, reading content only from its object
/// database: uncommitted changes are never included.
pub async fn current_commit(
    root: &Path,
    project: &str,
) -> Result<RepositoryScan> {
    let clone = LocalClone::open(root).await?;
    clone
        .scan(project, |repository| {
            Ok(Some(repository.head_commit()?.id))
        })
        .await?
        .context("a clone has a current commit")
}

/// Pin the commit of `reference`: a branch, a tag, a commit or an `origin/`
/// remote branch. One that the clone does not have is fetched from the
/// clone's own origin into `cache`, so the clone itself never changes. An
/// offline build uses what an earlier fetch left there.
pub async fn referenced_commit(
    network: &Network,
    root: &Path,
    project: &str,
    reference: &str,
    cache: &Path,
) -> Result<RepositoryScan> {
    let clone = LocalClone::open(root).await?;
    let wanted = reference.to_owned();
    let local = clone
        .scan(project, move |repository| {
            let found = repository
                .rev_parse_single(wanted.as_str())
                .or_else(|_| {
                    repository
                        .rev_parse_single(format!("origin/{wanted}").as_str())
                })
                .ok();
            Ok(match found {
                Some(found) => Some(found.object()?.peel_to_commit()?.id),
                None => None,
            })
        })
        .await?;
    if let Some(local) = local {
        return Ok(local);
    }
    clone
        .fetch(network, project, reference, cache)
        .await
        .with_context(|| {
            format!(
                "the Git reference {reference} is not in the clone, and could \
                 not be fetched from its origin"
            )
        })
}

/// A clone whose files, branches and tags stay as they are.
struct LocalClone {
    root: PathBuf,
}

impl LocalClone {
    async fn open(root: &Path) -> Result<Self> {
        Ok(Self { root: async_fs_io::canonicalize(root).await? })
    }

    fn repository(root: &Path) -> Result<gix::Repository> {
        let repository = gix::open(root).context("open local Git clone")?;
        ensure!(
            repository.workdir() == Some(root),
            "local repository must name the checkout root"
        );
        Ok(repository)
    }

    /// The commit that `find` names, or nothing when it finds none.
    async fn scan(
        &self,
        project: &str,
        find: impl FnOnce(&gix::Repository) -> Result<Option<gix::hash::ObjectId>>
        + Send
        + 'static,
    ) -> Result<Option<RepositoryScan>> {
        let (root, project) = (self.root.clone(), project.to_owned());
        let revision =
            tokio::task::spawn_blocking(move || -> Result<Option<Revision>> {
                let repository = Self::repository(&root)?;
                let Some(commit) = find(&repository)? else {
                    return Ok(None);
                };
                Revision::read(
                    &project,
                    RepositoryOrigin::of_checkout(&repository, &root)?,
                    &repository,
                    &repository.find_commit(commit)?,
                    false,
                )
                .map(Some)
            })
            .await??;
        Ok(revision.map(|revision| {
            RepositoryScan {
                root:       self.root.clone(),
                commit:     revision.commit.clone(),
                files:      Vec::new(),
                provenance: Arc::new(revision.clone()),
                revision:   Arc::new(revision),
            }
        }))
    }

    /// Where `origin` is fetched from. A web address loses its credentials:
    /// Git's credential helpers supply them, so none reach a message.
    async fn origin(&self) -> Result<String> {
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || {
            let repository = Self::repository(&root)?;
            let remote = repository
                .try_find_remote("origin")
                .context("the clone has no origin")??;
            let url = remote
                .url(gix::remote::Direction::Fetch)
                .context("origin remote has no fetch URL")?;
            Ok(match url.scheme {
                gix::url::Scheme::File => {
                    root.join(std::str::from_utf8(&url.path)?)
                        .to_str()
                        .context("the origin path must be UTF-8")?
                        .to_owned()
                },
                gix::url::Scheme::Http | gix::url::Scheme::Https => {
                    public_repository_url(&url.to_string())?.into()
                },
                _ => url.to_string(),
            })
        })
        .await?
    }

    async fn fetch(
        &self,
        network: &Network,
        project: &str,
        reference: &str,
        cache: &Path,
    ) -> Result<RepositoryScan> {
        let name = reference.strip_prefix("origin/").unwrap_or(reference);
        GitRef::try_new(name)?;
        let origin = self.origin().await?;
        let fetch = |name: String| {
            let origin = &origin;
            async move {
                remote_documentation(network, origin, &name, cache, project)
                    .await
            }
        };
        let branch = match fetch(name.to_owned()).await {
            Ok(scan) => return Ok(scan),
            Err(error) => error,
        };
        let exact = name.starts_with("refs/") ||
            gix::hash::ObjectId::from_hex(name.as_bytes()).is_ok();
        if exact || NetworkError::of(&branch).is_some() {
            return Err(branch);
        }
        fetch(format!("refs/tags/{name}")).await.map_err(|tag| {
            branch.context(format!("it is not a tag either: {tag:#}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = "urn:test:project";

    fn git(directory: &Path, arguments: &[&str]) -> Result<String> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(directory)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "tag.gpgsign=false",
            ])
            .args(arguments)
            .output()?;
        ensure!(
            output.status.success(),
            "git {arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    /// An origin with `main`, `feature/a` and the tag `v1`, and a clone that
    /// has only `main`.
    struct Fixture {
        folder:  tempfile::TempDir,
        feature: String,
        tag:     String,
    }

    impl Fixture {
        fn new() -> Result<Self> {
            let folder = tempfile::tempdir()?;
            let origin = folder.path().join("origin");
            std::fs::create_dir(&origin)?;
            git(&origin, &["init", "-q", "-b", "main"])?;
            let commit = |message: &str| {
                git(&origin, &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    message,
                ])
            };
            commit("tagged")?;
            git(&origin, &["tag", "-a", "v1", "-m", "v1"])?;
            let tag = git(&origin, &["rev-parse", "HEAD"])?;
            git(&origin, &["checkout", "-q", "-b", "feature/a"])?;
            commit("feature")?;
            let feature = git(&origin, &["rev-parse", "HEAD"])?;
            git(&origin, &["checkout", "-q", "main"])?;
            commit("main")?;
            git(folder.path(), &[
                "clone",
                "-q",
                "--single-branch",
                "--no-tags",
                "origin",
                "clone",
            ])?;
            Ok(Self { folder, feature, tag })
        }

        fn clone(&self) -> PathBuf { self.folder.path().join("clone") }

        async fn commit(
            &self,
            network: &Network,
            reference: &str,
        ) -> Result<String> {
            referenced_commit(
                network,
                &self.clone(),
                PROJECT,
                reference,
                &self.folder.path().join("cache"),
            )
            .await
            .map(|scan| scan.commit)
        }
    }

    #[tokio::test]
    async fn a_reference_that_the_clone_lacks_is_fetched_beside_it()
    -> Result<()> {
        let fixture = Fixture::new()?;
        let state = || -> Result<[String; 4]> {
            let clone = fixture.clone();
            Ok([
                git(&clone, &["for-each-ref"])?,
                git(&clone, &["status", "--porcelain=v2", "--branch"])?,
                git(&clone, &["count-objects", "-v"])?,
                std::fs::read_to_string(clone.join(".git/config"))?,
            ])
        };
        let before = state()?;
        let network = Network::online();
        for (reference, commit) in [
            ("feature/a", &fixture.feature),
            ("origin/feature/a", &fixture.feature),
            ("v1", &fixture.tag),
            (fixture.feature.as_str(), &fixture.feature),
        ] {
            assert_eq!(
                &fixture.commit(&network, reference).await?,
                commit,
                "{reference}"
            );
        }
        assert_eq!(state()?, before, "the clone is as it was");
        let main = fixture.commit(&network, "main").await?;
        assert_eq!(
            main,
            current_commit(&fixture.clone(), PROJECT).await?.commit
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_reference_that_exists_nowhere_is_an_error() -> Result<()> {
        let fixture = Fixture::new()?;
        let network = Network::online();
        // An earlier fetch must not stand in for the missing reference.
        fixture.commit(&network, "feature/a").await?;
        for reference in ["feature/b", "refs/heads/b", "a:b", "-x"] {
            let error = fixture.commit(&network, reference).await.unwrap_err();
            assert!(
                format!("{error:#}").contains(reference),
                "{error:#}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn an_offline_build_asks_no_remote_origin() -> Result<()> {
        let fixture = Fixture::new()?;
        git(&fixture.clone(), &[
            "remote",
            "set-url",
            "origin",
            "https://user:secret@git.invalid/o/r.git",
        ])?;
        let error = fixture
            .commit(&Network::offline(), "feature/a")
            .await
            .unwrap_err();
        assert!(NetworkError::is_offline(&error), "{error:#}");
        assert!(
            !format!("{error:#}").contains("secret"),
            "{error:#}"
        );
        Ok(())
    }
}
