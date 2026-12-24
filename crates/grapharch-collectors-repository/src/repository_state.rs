//! Whether a repository still says the same about the files in it.
use {
    anyhow::{Context, Result},
    sha2::{Digest, Sha256},
    std::path::Path,
};

/// Everything a build can read from the Git repository around its sources,
/// besides the sources themselves: the checked-out commit, the references,
/// the remotes and whether the work tree is modified. Equal states give
/// equal dates, authors, releases and links.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepositoryState([u8; 32]);

impl RepositoryState {
    /// The state of the repository enclosing `directory`, or `None` outside
    /// Git.
    pub async fn read(directory: &Path) -> Result<Option<Self>> {
        let directory = directory.to_owned();
        tokio::task::spawn_blocking(move || {
            let Some(root) =
                directory.ancestors().find(|dir| dir.join(".git").exists())
            else {
                return Ok(None);
            };
            let repo = gix::open(root).context("open Git repository")?;
            Self::of(&repo).map(Some)
        })
        .await?
    }

    fn of(repo: &gix::Repository) -> Result<Self> {
        let mut digest = Sha256::new();
        let mut add = |part: &[u8]| {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part);
        };
        add(repo
            .workdir()
            .map_or(&[], |root| root.as_os_str().as_encoded_bytes()));
        let head = repo.head()?;
        add(format!("{:?} {:?}", head.referent_name(), head.id()).as_bytes());
        for reference in repo.references()?.all()? {
            let reference = reference
                .map_err(|error| anyhow::anyhow!("read a Git ref: {error}"))?;
            add(reference.name().as_bstr());
            add(format!("{:?}", reference.target()).as_bytes());
        }
        // The remotes, and where the history of a shallow clone ends.
        for file in ["config", "shallow"] {
            match std::fs::read(repo.common_dir().join(file)) {
                Ok(content) => add(&content),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    add(&[])
                },
                Err(error) => {
                    return Err(error).context("read Git configuration");
                },
            }
        }
        add(&[u8::from(repo.is_dirty().context("read work tree status")?)]);
        Ok(Self(digest.finalize().into()))
    }
}

#[cfg(test)]
mod tests {
    use {super::*, std::process::Command};

    #[tokio::test]
    async fn commits_references_and_modifications_change_the_state()
    -> Result<()> {
        let root = tempfile::tempdir()?;
        let git = |arguments: &[&str]| {
            let done = Command::new("git")
                .current_dir(root.path())
                .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
                .args(["-c", "commit.gpgsign=false"])
                .args(arguments)
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
        };
        assert_eq!(RepositoryState::read(root.path()).await?, None);
        git(&["init", "--quiet"]);
        std::fs::write(root.path().join("page.md"), "# One")?;
        git(&["add", "page.md"]);
        git(&["commit", "--quiet", "-m", "one"]);
        let read = || RepositoryState::read(root.path());
        let first = read().await?;
        assert!(first.is_some());
        assert_eq!(first, read().await?);
        std::fs::write(root.path().join("page.md"), "# Two, longer")?;
        let modified = read().await?;
        assert_ne!(first, modified);
        git(&["commit", "--quiet", "-am", "two"]);
        let committed = read().await?;
        assert_ne!(first, committed);
        git(&["tag", "v1.0.0"]);
        assert_ne!(committed, read().await?);
        Ok(())
    }
}
