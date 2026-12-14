//! Forge metadata behind one trait, with one implementation per forge.
mod cache;
pub(super) mod client;
mod github;
mod gitlab;
mod metadata;

pub use client::ForgeAccess;
pub(crate) use {
    cache::ForgeCache,
    client::ForgeApi,
    github::github_settings,
    metadata::{ForgeMetadata, ForgeRelease, Visibility},
};

#[cfg(test)]
mod tests;
