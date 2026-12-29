//! Repository awareness: what Git, the forge and the package manifests say
//! about the repository being documented, recorded as RDF.
//!
//! The model is DOAP for the software project, its repository and releases,
//! schema.org for dates, keywords and discussion links, SPDX license IRIs,
//! and `ga:CodePackage` for each package a manifest declares. See the
//! "Repository metadata" section of the ontology guide.
mod build_edition;
mod deliverable;
mod discoverer;
mod facts;
mod families;

mod forge_api;
mod git_facts;
mod manifest;

pub mod page_revisions;
mod profile;
mod readme_summary;
mod record;
mod release_tags;
mod repository_state;

mod rust_source;
mod site_address;

#[cfg(test)]
use facts::DiagnosticCode;
pub(crate) use facts::RepositoryFacts;
pub use {
    build_edition::EditionEvidence,
    discoverer::RepositoryDiscoverer,
    families::{
        AUTHORITY_WITHOUT_NAME,
        FAMILY_MEMBERS_MISMATCH,
        REPOSITORIES_WITHOUT_FAMILY,
        REPOSITORY_FAMILIES_UNAVAILABLE,
        RepositoryFamilies,
    },
    forge_api::{ForgeAccess, OpenPullRequest, OpenPullRequests, SkipReason},
    record::RepositoryRecord,
    repository_state::RepositoryState,
    rust_source::{LooseRustFiles, RustSource},
    site_address::{SiteAddressFinder, UnknownSiteAddress},
};

pub mod repository_publications;
#[cfg(test)]
mod tests;
