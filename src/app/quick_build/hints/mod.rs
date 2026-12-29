//! What a project states about its own website, wherever it states it.
//!
//! A build infers a website from the sources. A `ga:SiteOverlay`, or a
//! `ga:Project` without targets, refines it, and so does the project whose
//! website target the inferred website stands for. All of them accept the
//! same statements, in any RDF file of the repository. This module finds
//! those files, decides which value counts where two state different ones,
//! and gives the build one set of statements.
mod files;
mod inspection;
mod merge;
mod page;
mod reader;
mod refining;
mod requested;
mod rules;
mod statement;
mod theme;
mod uncollected;
mod unmatched;

pub(super) use {
    inspection::PROCESSOR,
    merge::Publication,
    reader::SiteHints,
    requested::Requested,
};
