//! The families of repositories that a website's menu offers.
//!
//! An owner on GitHub describes its families in `.grapharch/families.ttl` of
//! its `.github` repository, and each repository states its own family in its
//! `.grapharch/grapharch.ttl`. This collector lists the owner's repositories,
//! reads both and records the menu.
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
mod statements;
#[cfg(test)]
mod tests;

pub use collector::{
    AUTHORITY_WITHOUT_NAME,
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
    repository::{Listing, OwnRepositories, Repository},
    statements::Statements,
};
