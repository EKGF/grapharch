//! The open pull requests of a GitHub repository that a build may preview.
use {
    super::client::{Client, below},
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::{
        exact_commit::exact_commit,
        network::Network,
        repository::forge::{ForgeKind, ForgeRepository},
    },
    serde::Deserialize,
};

const PER_PAGE: usize = 100;
const MAX_PAGES: usize = 10;
/// Largest accepted page: every record repeats two repositories and may hold
/// a long description.
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;

/// An open pull request from a branch of the repository itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenPullRequest {
    pub number: u64,
    pub title:  String,
    pub branch: String,
    /// The exact commit at the head of the branch when it was listed.
    pub commit: String,
}

/// Why an open pull request gets no preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// Its content is in another repository, whose owner is not trusted.
    Fork,
    /// A bot, such as one that updates dependencies, opened it.
    Bot,
}

/// The open pull requests of a repository, by number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenPullRequests {
    // bounded: MAX_PAGES pages.
    pub previews: Vec<OpenPullRequest>,
    // bounded: as above.
    pub skipped:  Vec<(u64, SkipReason)>,
}

#[derive(Deserialize)]
struct Record {
    number: u64,
    title:  String,
    user:   Option<User>,
    head:   Head,
    base:   Base,
}

#[derive(Deserialize)]
struct User {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Head {
    #[serde(rename = "ref")]
    branch: String,
    sha:    String,
    /// Absent when the fork was deleted.
    repo:   Option<Repository>,
}

#[derive(Deserialize)]
struct Base {
    repo: Repository,
}

#[derive(Deserialize)]
struct Repository {
    full_name: String,
}

impl SkipReason {
    fn of(record: &Record) -> Option<Self> {
        // The answer names both, so a renamed repository is still itself.
        let own =
            record.head.repo.as_ref().is_some_and(|head| {
                head.full_name == record.base.repo.full_name
            });
        if !own {
            return Some(Self::Fork);
        }
        record
            .user
            .as_ref()
            .is_some_and(|user| user.kind == "Bot")
            .then_some(Self::Bot)
    }

    /// The reason, to follow "pull request #1 has no preview: ".
    pub fn message(self) -> &'static str {
        match self {
            Self::Fork => "it comes from a fork",
            Self::Bot => "a bot opened it",
        }
    }
}

impl OpenPullRequests {
    /// Ask GitHub for every open pull request of `repository`. A failure is
    /// an error, never an empty list: a build that took it for one would
    /// remove the previews that are online.
    pub async fn of(
        network: &Network,
        repository: &ForgeRepository,
    ) -> Result<Self> {
        Self::read(network, repository, &|name| {
            std::env::var(name).ok()
        })
        .await
        .with_context(|| {
            format!(
                "list the open pull requests of {}",
                repository.path()
            )
        })
    }

    pub(super) async fn read(
        network: &Network,
        repository: &ForgeRepository,
        environment: &(dyn Fn(&str) -> Option<String> + Sync),
    ) -> Result<Self> {
        ensure!(
            repository.kind() == ForgeKind::GitHub,
            "only GitHub's pull requests can be previewed, and {} is on {}",
            repository.path(),
            repository.kind().label()
        );
        let (api, client) =
            super::client::resolve(network, repository, environment)?;
        let mut listed = Self::default();
        for page in 1..=MAX_PAGES {
            let records =
                Self::page(api.base(), &client, repository, page).await?;
            let last = records.len() < PER_PAGE;
            for record in records {
                listed.add(record)?;
            }
            if last {
                // A pull request that moves between pages is listed twice.
                listed.previews.sort_by_key(|preview| preview.number);
                listed.previews.dedup_by_key(|preview| preview.number);
                listed.skipped.sort_by_key(|(number, _)| *number);
                listed.skipped.dedup_by_key(|(number, _)| *number);
                return Ok(listed);
            }
        }
        bail!("more than {} are open", MAX_PAGES * PER_PAGE)
    }

    async fn page(
        base: &url::Url,
        client: &Client,
        repository: &ForgeRepository,
        page: usize,
    ) -> Result<Vec<Record>> {
        let url = below(
            base,
            &format!(
                "repos/{}/pulls?state=open&sort=created&direction=asc&\
                 per_page={PER_PAGE}&page={page}",
                repository.path()
            ),
        )?;
        let body = client
            .get_up_to(url, super::github::HEADERS, MAX_PAGE_BYTES)
            .await?
            .context(
                "GitHub does not show this repository; a private one needs \
                 GITHUB_TOKEN",
            )?;
        let records: Vec<Record> = serde_json::from_slice(&body)
            .context("GitHub pull request response")?;
        ensure!(
            records.len() <= PER_PAGE,
            "GitHub returned more records than requested"
        );
        Ok(records)
    }

    fn add(&mut self, record: Record) -> Result<()> {
        if let Some(reason) = SkipReason::of(&record) {
            self.skipped.push((record.number, reason));
            return Ok(());
        }
        exact_commit(&record.head.sha, "pull request head")?;
        self.previews.push(OpenPullRequest {
            number: record.number,
            title:  record.title,
            branch: record.head.branch,
            commit: record.head.sha,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use {super::*, std::collections::HashMap};

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    fn repository() -> ForgeRepository {
        ForgeRepository::from_remote("https://github.com/o/r")
            .unwrap()
            .unwrap()
    }

    fn path(page: usize) -> String {
        format!(
            "/api/repos/o/r/pulls?state=open&sort=created&direction=asc&\
             per_page=100&page={page}"
        )
    }

    fn record(number: usize, head: &str, user: &str) -> String {
        format!(
            r#"{{"number":{number},"title":"Change {number}",
              "user":{{"login":"someone","type":"{user}"}},
              "head":{{"ref":"b{number}","sha":"{COMMIT}","repo":{head}}},
              "base":{{"repo":{{"full_name":"o/new-name"}}}}}}"#
        )
    }

    async fn read(routes: HashMap<String, String>) -> Result<OpenPullRequests> {
        let (base, _) = super::super::tests::serve(routes).await;
        OpenPullRequests::read(&Network::online(), &repository(), &|name| {
            (name == "GITHUB_API_URL").then(|| base.clone())
        })
        .await
    }

    #[tokio::test]
    async fn forks_and_bots_get_no_preview() {
        let own = r#"{"full_name":"o/new-name"}"#;
        let body = [
            record(9, own, "User"),
            record(3, own, "Bot"),
            record(5, r#"{"full_name":"x/r"}"#, "User"),
            record(4, "null", "User"),
            record(2, own, "User"),
        ]
        .join(",");
        let listed = read(HashMap::from([(path(1), format!("[{body}]"))]))
            .await
            .unwrap();
        let numbers: Vec<u64> = listed
            .previews
            .iter()
            .map(|preview| preview.number)
            .collect();
        assert_eq!(numbers, [2, 9]);
        assert_eq!(listed.previews[0], OpenPullRequest {
            number: 2,
            title:  "Change 2".into(),
            branch: "b2".into(),
            commit: COMMIT.into(),
        });
        assert_eq!(listed.skipped, [
            (3, SkipReason::Bot),
            (4, SkipReason::Fork),
            (5, SkipReason::Fork),
        ]);
    }

    #[tokio::test]
    async fn every_page_is_read() {
        let own = r#"{"full_name":"o/new-name"}"#;
        let records = |numbers: std::ops::RangeInclusive<usize>| {
            format!(
                "[{}]",
                numbers
                    .map(|number| record(number, own, "User"))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        };
        let listed = read(HashMap::from([
            (path(1), records(1..=100)),
            // The first record moved to the next page meanwhile.
            (path(2), records(100..=101)),
        ]))
        .await
        .unwrap();
        assert_eq!(listed.previews.len(), 101);
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_read_is_an_error() {
        let missing = read(HashMap::new()).await.unwrap_err();
        assert!(
            format!("{missing:#}").contains("GITHUB_TOKEN"),
            "{missing:#}"
        );
        let own = r#"{"full_name":"o/new-name"}"#;
        let body = record(1, own, "User").replace(COMMIT, "main");
        assert!(
            read(HashMap::from([(path(1), format!("[{body}]"))]))
                .await
                .is_err(),
            "a head that is no exact commit"
        );
        let offline = OpenPullRequests::of(&Network::offline(), &repository())
            .await
            .unwrap_err();
        assert!(
            grapharch_core::network::NetworkError::is_offline(&offline),
            "{offline:#}"
        );
    }
}
