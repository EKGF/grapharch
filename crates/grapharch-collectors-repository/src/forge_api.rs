//! Forge metadata behind one trait, with one implementation per forge.
mod cache;
pub(super) mod client;
pub(super) mod github;
mod gitlab;
mod metadata;
mod pull_requests;

pub(crate) use {
    cache::ForgeCache,
    client::ForgeApi,
    github::github_settings,
    metadata::{ForgeMetadata, ForgeRelease, Visibility},
};
pub use {
    client::ForgeAccess,
    pull_requests::{OpenPullRequest, OpenPullRequests, SkipReason},
};

#[cfg(test)]
pub(super) mod tests;
