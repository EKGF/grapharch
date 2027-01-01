//! What every pipeline stage shares: the dataset and its writer, the
//! collector and documentor contracts, vocabulary, diagnostics, publication
//! definitions, and the read models of the KG, limits and source discovery.
//! Collectors, documentors, the planner and renderers depend on this module
//! and never on one another.

pub mod anchor;
pub mod anonymous_order;
pub mod badge;
pub mod build_policy;
pub mod catalogue;
pub mod chapter;
pub mod collection;
mod collector;
pub mod collector_kind;
mod collector_use;
pub mod content_blocks;
pub mod dataset;
pub mod declared_terms;
pub mod definitions;
pub mod diagnostic_graph;
pub mod diagnostics;
pub mod disabled_renderers;
pub mod distribution_kind;
pub mod documentor;
pub mod documentor_kind;
pub mod ekgid;
pub mod environment_file;
pub mod exact_commit;
pub mod family_arrangement;
pub mod family_limits;
pub mod file_identity;
pub mod fonts;
pub mod footnotes;
mod generated_markdown;
pub mod governance;
pub mod href;
pub mod icon;
mod image_asset;
pub mod image_assets;
pub mod image_hints;
pub mod issue_budget;
pub mod issue_kind;
pub mod issue_listing;
pub mod issue_severity;
pub mod language_range;
pub mod limits;
mod line_layout;
pub mod markdown;
pub mod markdown_escape;
pub mod markdown_outline;
pub mod mdx;
pub mod measure;
pub mod mermaid;
mod mistake;
pub mod namespace;
pub mod native_html;
pub mod network;
pub mod ontology;
pub mod orcid;
pub mod original_file;
pub mod output;
pub mod package;
pub mod page;
pub mod pdf_name;
pub mod pdf_standard;
pub mod placed_address;
pub mod plain_text;
pub mod publication_capacity;
pub mod publication_inventory;
pub mod publication_url;
pub mod quality_result;
pub mod rdf_list;
pub mod rdf_target;
pub mod reference;
pub mod remote_image;
pub mod repository;
pub mod resolved_plan;
pub mod resource_name;
pub mod rfc3339;
pub mod rustdoc;
pub mod scope_inclusion;
mod setting;
pub mod setting_places;
pub mod site_issue;
pub mod source_discovery;
pub mod source_file;
pub mod source_format;
mod source_lines;
pub mod source_link;
pub mod source_walk;
pub mod sparql;
pub mod specs;
pub mod stable_route;
pub mod stage_clock;
pub mod subject_limit;
pub mod svg_css;
pub(crate) mod svg_foreign_object;
pub(crate) mod svg_preamble;
pub(crate) mod svg_use;
pub mod table_subject;
pub mod target_links;
pub mod temporal;
pub mod theme;
pub mod theme_builtin;
pub mod thing_limit;
pub mod unresolved_image;
pub mod use_cases;
pub mod validated_revision;
pub mod validation;
pub mod view;
mod vocabulary;
pub mod website_address;
pub mod writer;

pub use {
    collector::{
        Collector,
        Described,
        MissingSource,
        SourceIdentity,
        SourceRole,
        UnreadableSource,
        collect_all,
    },
    collector_use::CollectorUse,
    generated_markdown::{GeneratedMarkdown, GeneratedPage},
    image_asset::ImageAsset,
    limits::{
        AUTHORED_MAX_PAGES,
        CODE_MAX_PAGES,
        COLLECTOR_USES,
        FLETCHER_MAX_DIAGRAMS,
        FLETCHER_MAX_SOURCE,
        FRAGMENT_BYTES,
        OBJECT_MAX_PAGES,
        OTHER_MAX_PAGES,
        WEBSITE_MAX_PAGES,
    },
    mistake::Mistake,
    scope_inclusion::{fragment_scopes, scopes},
    vocabulary::{
        ADR_INDEX_CLASS,
        ADR_RECORD_CLASS,
        LICENCE_ROLE,
        MARKDOWN_DESCRIPTION,
        ONTOLOGY_DESCRIPTIONS,
        TERM_ANNOTATIONS,
    },
};
