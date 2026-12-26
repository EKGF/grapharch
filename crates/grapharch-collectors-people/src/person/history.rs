//! The commit authors that a Git repository itself names, for a build that
//! GitHub does not answer.
use {
    super::github::Login,
    anyhow::{Context, Result},
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    },
};

/// The domain of the commit addresses GitHub gives to accounts that keep
/// their own address private: `<login>` or `<number>+<login>` before the `@`.
const GITHUB_ADDRESS: &str = "@users.noreply.github.com";
const MAX_NAME: usize = 256;

/// Who wrote the examined commits, by the name in the commits.
#[derive(Debug, Default)]
pub(super) struct GitHistory {
    // bounded: at most one entry per examined commit.
    pub(super) authors:      BTreeMap<String, GitAuthor>,
    pub(super) examined:     usize,
    pub(super) unattributed: usize,
    pub(super) complete:     bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct GitAuthor {
    pub(super) commits: usize,
    /// The GitHub account that a commit address names.
    pub(super) login:   Option<Login>,
}

impl GitHistory {
    /// The newest `limit` commits up to `commit`, read from the first of
    /// `repositories` that has it.
    pub(super) async fn read(
        repositories: &[PathBuf],
        commit: &str,
        limit: usize,
    ) -> Result<Self> {
        let repositories = repositories.to_vec();
        let commit = commit.to_owned();
        tokio::task::spawn_blocking(move || {
            for repository in &repositories {
                if let Some(history) = Self::of(repository, &commit, limit)? {
                    return Ok(history);
                }
            }
            Ok(Self::default())
        })
        .await?
    }

    fn of(
        repository: &Path,
        commit: &str,
        limit: usize,
    ) -> Result<Option<Self>> {
        let repository =
            gix::open(repository).context("open Git repository")?;
        let commit = gix::hash::ObjectId::from_hex(commit.as_bytes())?;
        if !repository.has_object(commit) {
            return Ok(None);
        }
        let mut history = Self {
            complete: !repository.is_shallow()?,
            ..Self::default()
        };
        let walk = repository
            .rev_walk([commit])
            .sorting(gix::revision::walk::Sorting::ByCommitTime(
                Default::default(),
            ))
            .all()?;
        for entry in walk {
            if history.examined == limit {
                history.complete = false;
                break;
            }
            let commit = entry?.object()?;
            let author = commit.author()?;
            history.record(
                &author.name.to_string(),
                &author.email.to_string(),
            );
        }
        Ok(Some(history))
    }

    fn record(&mut self, name: &str, address: &str) {
        self.examined += 1;
        let name = name.split_whitespace().collect::<Vec<_>>().join(" "); // bounded: one commit header.
        // A bot is no person, and an address is never published.
        if name.is_empty() ||
            name.ends_with("[bot]") ||
            name.contains('@') ||
            name.chars().any(char::is_control) ||
            name.chars().count() > MAX_NAME
        {
            self.unattributed += 1;
            return;
        }
        let author = self.authors.entry(name).or_default();
        author.commits += 1;
        if author.login.is_none() {
            author.login = Self::login(address);
        }
    }

    fn login(address: &str) -> Option<Login> {
        let account = address.strip_suffix(GITHUB_ADDRESS)?;
        let login = account
            .split_once('+')
            .map_or(account, |(_number, login)| login);
        Login::try_new(login).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{GitHistory, Login};

    #[test]
    fn authors_are_named_by_their_commits_and_addresses_name_accounts() {
        let mut history = GitHistory::default();
        for (name, address) in [
            ("Alice  Example", "alice@example.org"),
            (
                "Alice Example",
                "12345+Alice-X@users.noreply.github.com",
            ),
            ("Bob", "bob@users.noreply.github.com"),
            ("Carol", "carol@example.org"),
            (
                "dependabot[bot]",
                "1+dependabot[bot]@users.noreply.github.com",
            ),
            ("someone@example.org", "someone@example.org"),
        ] {
            history.record(name, address);
        }
        assert_eq!((history.examined, history.unattributed), (6, 2));
        let authors = history
            .authors
            .into_iter()
            .map(|(name, author)| (name, author.commits, author.login))
            .collect::<Vec<_>>();
        assert_eq!(authors, [
            (
                "Alice Example".into(),
                2,
                Some(Login::try_new("Alice-X").unwrap())
            ),
            (
                "Bob".into(),
                1,
                Some(Login::try_new("bob").unwrap())
            ),
            ("Carol".into(), 1, None),
        ]);
    }
}
