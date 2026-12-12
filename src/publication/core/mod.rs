//! What every pipeline stage shares: the collector contract, shared types
//! and read models of the KG, vocabulary, limits and source discovery.
//! Collectors, documentors, the planner and renderers depend on this module
//! and never on one another.

pub(crate) mod class_diagram_legend;
mod collector;
pub(crate) mod definitions;
pub(crate) mod documentor_kind;
mod generated_markdown;
mod image_asset;
mod limits;
pub(crate) mod markdown_escape;
pub(crate) mod page;
pub(crate) mod plain_text;
pub(crate) mod publication_inventory;
pub(crate) mod rdf_list;
pub(crate) mod scope_inclusion;
pub(crate) mod source_discovery;
pub(crate) mod source_format;
pub(crate) mod specs;
pub(crate) mod theme_builtin;
mod vocabulary;

pub use {
    collector::{Collector, SourceIdentity, collect_all},
    limits::{COLLECTOR_USES, MAX_RDF_BYTES},
};
pub(crate) use {
    generated_markdown::{GeneratedMarkdown, GeneratedPage},
    image_asset::ImageAsset,
    limits::{CODE_MAX_PAGES, FLETCHER_MAX_SOURCE},
    scope_inclusion::{fragment_scopes, scopes},
    vocabulary::{
        ADR_INDEX_CLASS,
        ADR_RECORD_CLASS,
        LICENCE_ROLE,
        MARKDOWN_DESCRIPTION,
        ONTOLOGY_DESCRIPTIONS,
    },
};
