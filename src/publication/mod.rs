//! Graph-backed publication definitions, independent of output placement.

mod anchor;
pub mod assembly;
mod badge;
pub mod build_policy;
mod catalogue;
pub(crate) mod chapter;
pub mod cli;
pub mod collect;
mod collection;
mod content_blocks;
pub(crate) mod core;
pub mod dataset;
mod diagnostic_graph;
pub mod diagnostics;
pub(crate) mod disabled_renderers;
pub mod document;
mod gallery;
pub mod governance;
mod graph_placement;
pub mod hosting;
mod href;
pub(crate) mod issue_severity;
mod language_range;
pub(crate) mod limits;
mod markdown;
pub(crate) mod markdown_outline;
mod mcp;
mod mermaid;
mod native_html;
pub mod ontology_family;
mod ontology_specification;
pub mod orcid;
pub mod pdf_name;
pub mod plan;
pub mod quick_build;
pub(crate) mod rdf_target;
pub(crate) mod reference;
pub mod remote_image;
pub mod render;
pub(crate) mod repository;
pub mod revision_build;
pub mod scope;
mod showcase_configuration;
pub mod showcases;
mod showcases_mkdocs;
mod showcases_repository;
mod showcases_revision;
mod showcases_semantic;
pub(crate) mod site_issue;
pub(crate) mod source_link;
pub(crate) mod source_walk;
pub(crate) mod stable_route;
mod table_subject;
mod target_links;
mod temporal;
mod theme;
mod validation;
mod vendored;
pub mod view;
mod vocabulary;
pub mod website;
pub mod writer;

pub use {
    self::core::definitions::{Renderer, Target},
    validation::validate,
};

/// Namespace shared by normalized instructions, fragments, and publication
/// plans.
pub const NAMESPACE: &str = "https://ekgf.org/ontology/grapharch#";
/// RDF type predicate.
pub const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// Construct a vocabulary IRI from a trusted local term name.
pub fn term(local: &str) -> oxrdf::NamedNode {
    oxrdf::NamedNode::new_unchecked(format!("{NAMESPACE}{local}"))
}

pub mod sparql;

pub(crate) mod image_assets;
mod svg_css;
mod svg_foreign_object;
mod svg_preamble;
mod svg_use;

pub(crate) mod image_hints;

pub(crate) mod icon;

pub(crate) mod footnotes;

mod rustdoc;
