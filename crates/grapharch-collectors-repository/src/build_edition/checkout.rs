//! What a Git work tree says about the branch or tag it holds.
use {
    super::{BranchName, TagName},
    anyhow::{Context, Result},
    grapharch_core::pdf_name::Edition,
    std::path::{Path, PathBuf},
};

const ORIGIN: &str = "refs/remotes/origin/";

/// The state of one work tree.
#[derive(Clone, Debug)]
pub(super) struct Checkout {
    /// Its own Git directory, which holds its `HEAD`.
    pub(super) git_directory: PathBuf,
    /// The branch checked out; none when `HEAD` is detached.
    pub(super) branch:        Option<BranchName>,
    /// The default branch of `origin`, when the clone recorded it.
    pub(super) default:       Option<BranchName>,
    /// The commit is the newest one known of the default branch.
    at_default:               bool,
    /// The only tag of the commit. Several leave open which one is meant.
    tag:                      Option<TagName>,
    /// The path of `origin`, such as `owner/repository`.
    remote:                   Option<String>,
}

impl Checkout {
    /// The work tree that holds `source`, or `None` outside Git.
    pub(super) async fn enclosing(source: &Path) -> Result<Option<Self>> {
        let source = source.to_owned();
        tokio::task::spawn_blocking(move || {
            let Some(root) =
                source.ancestors().find(|dir| dir.join(".git").exists())
            else {
                return Ok(None);
            };
            let repo = gix::open(root).context("open Git repository")?;
            Self::of(&repo).map(Some)
        })
        .await?
    }

    fn of(repo: &gix::Repository) -> Result<Self> {
        let head = repo.head().context("read HEAD")?;
        let commit = head.id().map(gix::Id::detach);
        let branch = head.referent_name().and_then(|name| {
            BranchName::of_reference(&name.as_bstr().to_string())
        });
        let default = Self::default_branch(repo)?;
        let at_default = match (&default, commit) {
            (Some(default), Some(commit)) => {
                Self::commit_of(repo, &format!("{ORIGIN}{}", default.0))? ==
                    Some(commit)
            },
            _ => false,
        };
        // Only a detached commit can be that of a tag.
        let tag = match (&branch, commit) {
            (None, Some(commit)) => Self::only_tag(repo, commit)?,
            _ => None,
        };
        let remote = match repo.try_find_remote("origin") {
            Some(remote) => {
                remote?
                    .url(gix::remote::Direction::Fetch)
                    .map(|url| url.path.to_string())
            },
            None => None,
        };
        Ok(Self {
            git_directory: repo.git_dir().to_owned(),
            branch,
            default,
            at_default,
            tag,
            remote,
        })
    }

    fn default_branch(repo: &gix::Repository) -> Result<Option<BranchName>> {
        let Some(reference) =
            repo.try_find_reference(&format!("{ORIGIN}HEAD"))?
        else {
            return Ok(None);
        };
        let gix::refs::TargetRef::Symbolic(target) = reference.target() else {
            return Ok(None);
        };
        Ok(target
            .as_bstr()
            .to_string()
            .strip_prefix(ORIGIN)
            .and_then(BranchName::new))
    }

    fn commit_of(
        repo: &gix::Repository,
        reference: &str,
    ) -> Result<Option<gix::ObjectId>> {
        Ok(match repo.try_find_reference(reference)? {
            Some(mut reference) => {
                reference.peel_to_commit().ok().map(|commit| commit.id)
            },
            None => None,
        })
    }

    fn only_tag(
        repo: &gix::Repository,
        commit: gix::ObjectId,
    ) -> Result<Option<TagName>> {
        let mut found = None;
        for reference in repo.references()?.tags()? {
            let mut reference = reference
                .map_err(|error| anyhow::anyhow!("read a Git tag: {error}"))?;
            let name = reference.name().shorten().to_string();
            if reference
                .peel_to_commit()
                .is_ok_and(|tagged| tagged.id == commit)
            {
                if found.is_some() {
                    return Ok(None);
                }
                found = TagName::new(&name);
            }
        }
        Ok(found)
    }

    /// Whether `origin` is the repository that a forge calls `path`.
    pub(super) fn is_clone_of(&self, path: &str) -> bool {
        let Some(remote) = &self.remote else {
            return false
        };
        let remote = remote.trim_matches('/').to_ascii_lowercase();
        let remote = remote.strip_suffix(".git").unwrap_or(&remote);
        let path = path.trim_matches('/').to_ascii_lowercase();
        !path.is_empty() &&
            remote.strip_suffix(&path).is_some_and(|before| {
                before.is_empty() || before.ends_with('/')
            })
    }

    /// The edition as far as Git alone tells.
    pub(super) fn edition(&self) -> Edition {
        match (&self.branch, &self.default, &self.tag) {
            (Some(branch), default, _) => branch.edition(default.as_ref()),
            // A tag on the default branch itself does not make its build one
            // of the tag, and that branch has to be known to tell.
            (None, Some(_), Some(tag)) if !self.at_default => tag.edition(),
            _ => Edition::Default,
        }
    }
}
