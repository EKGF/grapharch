//! The open pull requests that a build previews beside the revisions it
//! publishes, and what it says about the others.
use {
    super::revision::{ContentRevision, MAX_REVISIONS},
    anyhow::{Context, Result},
    grapharch_collectors_repository::{OpenPullRequest, OpenPullRequests},
    grapharch_core::{network::Network, repository::forge::ForgeRepository},
    std::{collections::BTreeMap, fmt},
};

/// A preview whose own content cannot be rendered. The build starts again
/// without it, because the website already lists it.
#[derive(Debug)]
pub(in crate::app::quick_build) struct FailedPreview {
    pub(in crate::app::quick_build) number: u64,
}

impl fmt::Display for FailedPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "preview pull request #{}", self.number)
    }
}

/// Why pull requests have no preview, by number.
// bounded: the previews of one build.
pub(in crate::app::quick_build) type FailedPreviews = BTreeMap<u64, String>;

/// The repository whose content the specifications are built from.
#[derive(Clone, Copy)]
pub(in crate::app::quick_build) struct ContentRepository<'a> {
    pub(in crate::app::quick_build) name:    Option<&'a str>,
    pub(in crate::app::quick_build) forge:   Option<&'a ForgeRepository>,
    pub(in crate::app::quick_build) network: &'a Network,
    /// The previews that an earlier attempt of this build could not render.
    pub(in crate::app::quick_build) failed:  &'a FailedPreviews,
}

impl ContentRepository<'_> {
    async fn open_pull_requests(&self) -> Result<OpenPullRequests> {
        let forge = self.forge.context(
            "ga:OpenPullRequests needs a clone whose origin is on GitHub",
        )?;
        OpenPullRequests::of(self.network, forge).await
    }
}

/// Something that a project publishes and that could not be read.
#[derive(Debug)]
pub(in crate::app::quick_build) struct UnreadRevision {
    /// What is missing from the website, such as `spec/finance/v1/`.
    pub(in crate::app::quick_build) missing: String,
    error:                                   String,
}

impl fmt::Display for UnreadRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} could not be read: {}",
            self.missing, self.error
        )
    }
}

/// What the build says about the revisions that are not published.
#[derive(Debug, Default)]
pub(in crate::app::quick_build) struct RevisionReport {
    /// Pull requests without a preview, which is not a failure.
    // bounded: the listed pull requests.
    pub(in crate::app::quick_build) omitted: Vec<String>,
    /// Revisions that could not be read. The build fails once everything
    /// else is written, so a deployment does not remove what is online.
    // bounded: the declared revisions and one pull request list.
    pub(in crate::app::quick_build) unread: Vec<UnreadRevision>,
}

impl RevisionReport {
    pub(super) fn miss(&mut self, missing: String, error: &anyhow::Error) {
        self.unread
            .push(UnreadRevision { missing, error: format!("{error:#}") });
    }

    pub(super) fn omit(&mut self, number: u64, reason: &str) {
        self.omitted.push(format!(
            "pull request #{number} has no preview: {reason}"
        ));
    }
}

/// The open pull requests, listed when a project first asks for them.
pub(super) struct PullRequestPreviews<'a> {
    repository: ContentRepository<'a>,
    listed:     Option<Vec<OpenPullRequest>>,
}

impl<'a> PullRequestPreviews<'a> {
    pub(super) fn new(repository: ContentRepository<'a>) -> Self {
        Self { repository, listed: None }
    }

    async fn listed(
        &mut self,
        report: &mut RevisionReport,
    ) -> &[OpenPullRequest] {
        if self.listed.is_none() {
            let previews = match self.repository.open_pull_requests().await {
                Ok(open) => {
                    for (number, reason) in open.skipped {
                        report.omit(number, reason.message());
                    }
                    open.previews
                },
                Err(error) => {
                    report.miss("the open pull requests".to_owned(), &error);
                    Vec::new()
                },
            };
            self.listed = Some(previews);
        }
        self.listed.as_deref().unwrap_or_default()
    }

    /// Add the open pull requests to the `declared` revisions, after them.
    /// The newest are kept when not all of them fit.
    pub(super) async fn beside(
        &mut self,
        mut declared: Vec<ContentRevision>,
        report: &mut RevisionReport,
    ) -> Vec<ContentRevision> {
        let failed = self.repository.failed;
        let mut previews = Vec::new(); // bounded: the listed pull requests.
        for request in self.listed(report).await {
            if let Some(reason) = failed.get(&request.number) {
                report.omit(request.number, reason);
            } else if declared
                .iter()
                .any(|revision| revision.names_branch(&request.branch))
            {
                report.omit(
                    request.number,
                    "its branch is published as a version",
                );
            } else {
                previews.push(ContentRevision::preview(request));
            }
        }
        let room = MAX_REVISIONS.saturating_sub(declared.len());
        let excess = previews.len().saturating_sub(room);
        for (number, _) in previews
            .drain(..excess)
            .filter_map(|preview| Some((preview.pull_request()?, preview)))
        {
            report.omit(
                number,
                &format!(
                    "a specification has at most {MAX_REVISIONS} versions, \
                     and newer pull requests are open"
                ),
            );
        }
        if previews.is_empty() {
            return declared;
        }
        declared.append(&mut previews);
        // The cards keep this order, whatever the titles.
        for (order, revision) in (0..).zip(&mut declared) {
            revision.label.order = Some(order);
        }
        declared
    }
}
