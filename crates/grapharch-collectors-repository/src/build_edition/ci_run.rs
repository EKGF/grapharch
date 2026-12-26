//! What a CI run says it builds, on GitHub Actions and GitLab CI/CD.
use {
    super::{BranchName, TagName, checkout::Checkout},
    grapharch_core::pdf_name::{Edition, Slug},
    serde::Deserialize,
    std::{num::NonZeroU64, path::Path},
};

/// Most bytes of a GitHub event file that are read.
const MAX_EVENT_BYTES: usize = 32 * 1024 * 1024;

/// What the run builds.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Built {
    /// A pull request, or a merge request of GitLab.
    PullRequest(NonZeroU64),
    Tag(TagName),
    Branch(BranchName),
}

/// One CI run of a repository.
#[derive(Clone, Debug)]
pub(super) struct CiRun {
    /// The repositories whose clone the run builds, such as `owner/name`: its
    /// own, and for a pull request also the one the changes come from.
    // bounded: at most two.
    repositories: Vec<String>,
    built:        Option<Built>,
    default:      Option<BranchName>,
}

/// The parts of a GitHub event that tell the edition.
#[derive(Debug, Default, Deserialize)]
struct GitHubEvent {
    pull_request: Option<PullRequest>,
    repository:   Option<EventRepository>,
}

#[derive(Debug, Deserialize)]
struct PullRequest {
    number: NonZeroU64,
    head:   Option<PullRequestHead>,
}

#[derive(Debug, Deserialize)]
struct PullRequestHead {
    /// Missing when the fork was deleted.
    repo: Option<EventRepository>,
}

#[derive(Debug, Deserialize)]
struct EventRepository {
    full_name:      Option<String>,
    default_branch: Option<String>,
}

impl GitHubEvent {
    /// The event at `path`; one that cannot be read says nothing.
    async fn read(path: Option<String>) -> Self {
        let Some(path) = path else {
            return Self::default()
        };
        let bytes =
            match async_fs_io::read_bounded(Path::new(&path), MAX_EVENT_BYTES)
                .await
            {
                Ok(bytes) => bytes,
                Err(error) => {
                    tracing::debug!("no GitHub event: {error}");
                    return Self::default();
                },
            };
        serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            tracing::debug!("the GitHub event is not understood: {error}");
            Self::default()
        })
    }
}

impl CiRun {
    /// The run that `lookup` describes with its environment variables, or
    /// `None` outside the supported CI systems.
    pub(super) async fn from_lookup(
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Option<Self> {
        let get = |name: &str| lookup(name).filter(|value| !value.is_empty());
        if get("GITHUB_ACTIONS").as_deref() == Some("true") {
            let event = GitHubEvent::read(get("GITHUB_EVENT_PATH")).await;
            return Some(Self::github(get, event));
        }
        if get("GITLAB_CI").as_deref() == Some("true") {
            return Some(Self::gitlab(get));
        }
        None
    }

    fn github(
        get: impl Fn(&str) -> Option<String>,
        event: GitHubEvent,
    ) -> Self {
        let reference = get("GITHUB_REF").unwrap_or_default();
        // The event names the pull request also where the reference is that
        // of its base branch.
        let number = event
            .pull_request
            .as_ref()
            .map(|request| request.number)
            .or_else(|| {
                reference
                    .strip_prefix("refs/pull/")?
                    .split('/')
                    .next()?
                    .parse()
                    .ok()
            });
        let built = match number {
            Some(number) => Some(Built::PullRequest(number)),
            None => {
                match reference.strip_prefix("refs/tags/") {
                    Some(tag) => TagName::new(tag).map(Built::Tag),
                    None => {
                        BranchName::of_reference(&reference).map(Built::Branch)
                    },
                }
            },
        };
        let fork = event
            .pull_request
            .and_then(|request| request.head?.repo?.full_name);
        Self {
            repositories: get("GITHUB_REPOSITORY")
                .into_iter()
                .chain(fork)
                .collect(), // bounded: two.
            built,
            default: event
                .repository
                .and_then(|repository| repository.default_branch)
                .and_then(|name| BranchName::new(&name)),
        }
    }

    fn gitlab(get: impl Fn(&str) -> Option<String>) -> Self {
        let request = get("CI_MERGE_REQUEST_IID")
            .or_else(|| get("CI_EXTERNAL_PULL_REQUEST_IID"))
            .and_then(|number| number.parse().ok())
            .map(Built::PullRequest);
        let tag = || Some(Built::Tag(TagName::new(&get("CI_COMMIT_TAG")?)?));
        let branch = || {
            Some(Built::Branch(BranchName::new(&get(
                "CI_COMMIT_BRANCH",
            )?)?))
        };
        Self {
            repositories: get("CI_PROJECT_PATH")
                .into_iter()
                .chain(get("CI_MERGE_REQUEST_SOURCE_PROJECT_PATH"))
                .collect(), // bounded: two.
            built:        request.or_else(tag).or_else(branch),
            default:      get("CI_DEFAULT_BRANCH")
                .and_then(|name| BranchName::new(&name)),
        }
    }

    /// Whether the run is about the repository of `checkout`. A run may also
    /// clone others, whose branches it says nothing about.
    pub(super) fn is_of(&self, checkout: &Checkout) -> bool {
        self.repositories
            .iter()
            .any(|path| checkout.is_clone_of(path))
    }

    /// The default branch of its repository, when the run says so.
    pub(super) fn default_branch(&self) -> Option<&BranchName> {
        self.default.as_ref()
    }

    /// The edition that the run makes of `checkout`, its own repository.
    pub(super) fn edition(&self, checkout: &Checkout) -> Edition {
        let default = self.default.as_ref().or(checkout.default.as_ref());
        match (&self.built, &checkout.branch) {
            (Some(Built::PullRequest(number)), _) => {
                Edition::Named(
                    Slug::try_new(&format!("pr-{number}"))
                        .expect("a number makes a valid slug"),
                )
            },
            (Some(Built::Tag(tag)), _) => tag.edition(),
            // A run of one branch may have checked out another.
            (_, Some(branch)) | (Some(Built::Branch(branch)), None) => {
                branch.edition(default)
            },
            (None, None) => checkout.edition(),
        }
    }
}
