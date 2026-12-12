//! Small source adapters that normalize authored content and native hints to
//! RDF.

mod abbreviations;
pub(crate) mod adr;
mod anchors;
pub(crate) mod api;
mod authored;
pub(crate) mod authored_use_cases;
mod badge_images;
mod badges;
mod blank_nodes;
pub(crate) mod configured;
pub mod configured_git;
pub(crate) mod data_file;
pub(crate) mod data_schema;
mod diagram_bindings;
mod endpoint;
mod figures;
pub(crate) mod fletcher;
pub mod git;
mod hashing_reader;
mod http_rdf;
mod image;
mod includes;
pub(crate) mod kind;
mod local_image;
mod markdown_images;
mod markdown_structure;
mod material_blocks;
pub(crate) mod mdbook;
pub(crate) mod mkdocs;
mod module_hints;
mod page_presentation;
mod page_regions;
mod pages_navigation;
pub(crate) mod people;
pub mod plantuml;
pub(crate) use diagram_bindings::bindings as diagram_bindings;
mod preamble;
pub(crate) mod published_artifact;
pub(crate) mod python;
mod rdf;
mod reference_facts;
mod repository_publications;
mod repository_sections;
pub(crate) mod semantic_images;
mod source;
pub(crate) mod source_checkout;
mod tabular;
mod text_asset;
pub(crate) mod umbrella_source;
mod w3c;

pub use {
    crate::publication::core::{Collector, SourceIdentity, collect_all},
    authored::{MarkdownFile, SparqlFile},
    endpoint::{SparqlEndpointSource, SparqlSourceConfig},
    http_rdf::RdfUrl,
    image::HttpImage,
    local_image::LocalImageFile,
    markdown_images::{
        AssetCollectorFactory,
        HttpImageRequest,
        http_image_collectors,
        http_image_collectors_in,
        http_image_collectors_with_factory,
    },
    preamble::HtmlPreambleFile,
    rdf::RdfFile,
    tabular::TabularFile,
    text_asset::TextAssetFile,
    w3c::W3cSpecificationFile,
};
pub(crate) use {
    crate::publication::core::{GeneratedPage, ImageAsset, page},
    authored::{GeneratedMarkdownFiles, RepositoryInput},
    markdown_images::{cached_http_image, default_http_image_factory},
    source::MAX_RDF_BYTES,
};

mod image_fragments;
mod image_source;
mod image_variants;

mod inline_icons;
