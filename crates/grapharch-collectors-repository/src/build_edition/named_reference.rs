//! What a Git reference names: a branch or a tag.
use {
    super::{BranchName, TagName},
    anyhow::{Context, Result},
    std::path::Path,
};

/// The branch or tag that a reference such as `origin/main` or `v1.2.0`
/// names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum NamedReference {
    Branch(BranchName),
    Tag(TagName),
}

impl NamedReference {
    /// What `reference` names in the repository that holds `source`, or
    /// `None` for a commit and outside Git.
    pub(super) async fn find(
        source: &Path,
        reference: &str,
    ) -> Result<Option<Self>> {
        if let Some(tag) = reference.strip_prefix("refs/tags/") {
            return Ok(TagName::new(tag).map(Self::Tag));
        }
        let name = ["refs/heads/", "refs/remotes/origin/", "origin/"]
            .into_iter()
            .find_map(|prefix| reference.strip_prefix(prefix));
        if let Some(name) = name {
            return Ok(BranchName::new(name).map(Self::Branch));
        }
        let source = source.to_owned();
        let name = reference.to_owned();
        tokio::task::spawn_blocking(move || {
            let Some(root) =
                source.ancestors().find(|dir| dir.join(".git").exists())
            else {
                return Ok(None);
            };
            let repo = gix::open(root).context("open Git repository")?;
            Self::of(&repo, &name)
        })
        .await?
    }

    fn of(repo: &gix::Repository, name: &str) -> Result<Option<Self>> {
        let known = |folder: &str| -> Result<bool> {
            Ok(repo
                .try_find_reference(&format!("{folder}{name}"))?
                .is_some())
        };
        if known("refs/heads/")? || known("refs/remotes/origin/")? {
            return Ok(BranchName::new(name).map(Self::Branch));
        }
        if known("refs/tags/")? {
            return Ok(TagName::new(name).map(Self::Tag));
        }
        // A commit has no name. Another reference is one that only `origin`
        // has, and most of those are branches.
        let commit = name.len() >= 7 &&
            name.bytes().all(|byte| byte.is_ascii_hexdigit());
        Ok(if commit {
            None
        } else {
            BranchName::new(name).map(Self::Branch)
        })
    }
}
