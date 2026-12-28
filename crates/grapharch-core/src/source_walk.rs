//! The one repository-aware walker behind every automatic source discovery.
//!
//! Discovery honours the ignore files a repository already maintains, with or
//! without a `.git` directory, skips agent instructions, planning notes and
//! test fixtures by default, and selects a typed, configurable number of
//! sources. It reports those beyond that number instead of failing.
mod budget;
mod configured;
mod defaults;
mod fingerprint;
mod inclusions;
mod left_out;
mod loose_code;
mod selection;
mod walker;

pub use {
    budget::SourceBudget,
    configured::{GRAPHARCH_DIRECTORY, has_grapharch_directory},
    fingerprint::SourceFingerprint,
    left_out::{LeftOutReport, LeftOutSources},
    loose_code::LooseCode,
    selection::{EverySource, SiteDefinitions, SourceSelection},
    walker::SourceWalk,
};

#[cfg(test)]
mod tests;
