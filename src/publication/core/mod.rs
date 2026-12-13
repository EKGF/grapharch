//! What every pipeline stage shares: the dataset and its writer, the
//! collector and documentor contracts, vocabulary, diagnostics, publication
//! definitions, and the read models of the KG, limits and source discovery.
//! Collectors, documentors, the planner and renderers depend on this module
//! and never on one another.

pub(crate) mod anchor;
pub(crate) mod anonymous_order;
pub(crate) mod badge;
pub mod build_policy;
pub(crate) mod catalogue;
pub(crate) mod chapter;
pub(crate) mod class_diagram;
pub(crate) mod class_diagram_legend;
pub(crate) mod collection;
mod collector;
pub(crate) mod collector_kind;
pub(crate) mod content_blocks;
pub mod dataset;
pub(crate) mod declared_terms;
pub mod definitions;
pub(crate) mod diagnostic_graph;
pub mod diagnostics;
pub(crate) mod disabled_renderers;
pub mod documentor;
pub(crate) mod documentor_kind;
pub(crate) mod exact_commit;
pub(crate) mod family_arrangement;
pub(crate) mod family_limits;
pub(crate) mod footnotes;
mod generated_markdown;
pub mod governance;
pub(crate) mod href;
pub(crate) mod icon;
mod image_asset;
pub(crate) mod image_assets;
pub(crate) mod image_hints;
pub(crate) mod issue_severity;
pub(crate) mod language_range;
mod limits;
pub(crate) mod markdown;
pub(crate) mod markdown_escape;
pub(crate) mod markdown_outline;
pub(crate) mod mermaid;
pub mod namespace;
pub(crate) mod native_html;
pub mod orcid;
pub(crate) mod page;
pub mod pdf_name;
pub(crate) mod pdf_standard;
pub(crate) mod plain_text;
pub(crate) mod publication_inventory;
pub mod publication_url;
pub(crate) mod rdf_list;
pub(crate) mod rdf_target;
pub(crate) mod reference;
pub mod remote_image;
pub(crate) mod repository;
pub mod resolved_plan;
pub(crate) mod rustdoc;
pub(crate) mod scope_inclusion;
pub(crate) mod shacl_class_view;
pub(crate) mod site_issue;
pub(crate) mod source_discovery;
pub(crate) mod source_format;
pub(crate) mod source_link;
pub(crate) mod source_walk;
pub mod sparql;
pub(crate) mod specs;
pub(crate) mod stable_route;
pub(crate) mod svg_css;
pub(crate) mod svg_foreign_object;
pub(crate) mod svg_preamble;
pub(crate) mod svg_use;
pub(crate) mod table_subject;
pub(crate) mod target_links;
pub(crate) mod temporal;
pub(crate) mod theme;
pub(crate) mod theme_builtin;
pub(crate) mod validated_revision;
pub(crate) mod validation;
pub(crate) mod vendored;
pub mod view;
mod vocabulary;
pub mod writer;

pub use {
    collector::{Collector, SourceIdentity, collect_all},
    limits::{COLLECTOR_USES, MAX_RDF_BYTES},
    validation::validate,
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
