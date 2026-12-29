//! The families of repositories that a website's menu offers.
//!
//! An owner on GitHub describes its families in `.grapharch/families.ttl` of
//! its `.github` repository, and each repository states its own family in its
//! `.grapharch/grapharch.ttl`. This collector lists the owner's repositories,
//! reads both and records the menu. A repository can name another root than
//! `.github`; then only the repositories that this root lists are read, or
//! none when a local checkout of it is given: see [`FamiliesRoot`].
//!
//! What a website may name follows the visibility of the repository that it is
//! built from, never what the build's token can read: see [`Audience`].
mod audience;
mod authorities;
#[cfg(test)]
mod authority_tests;
mod cache;
mod collector;
mod github;
mod groups;
mod menu;
mod owner;
mod readme_title;
mod record;
mod repository;
mod root;
#[cfg(test)]
mod root_tests;
mod statements;
#[cfg(test)]
mod tests;

pub use collector::{
    AUTHORITY_WITHOUT_NAME,
    FAMILY_MEMBERS_MISMATCH,
    REPOSITORIES_WITHOUT_FAMILY,
    REPOSITORY_FAMILIES_UNAVAILABLE,
    RepositoryFamilies,
};
use {
    audience::Audience,
    authorities::Authorities,
    cache::{KeptListing, ListingCache},
    github::GitHubOwner,
    groups::{Group, Groups},
    menu::Menu,
    owner::{Owner, Profile},
    repository::{Basis, Listing, OwnRepositories, Repository},
    root::{FamiliesRoot, LocalRoot, Members},
    statements::Statements,
};
