//! Render engine: the plan model, Markdown and Typst markup, content entries,
//! publication identity, Typst compilation, fonts, files, staging, records and
//! the shared page components every renderer suite builds on. Not a suite.

pub mod abbreviations;
pub mod appendix;
pub mod artifact_budget;
pub(crate) mod callouts;
pub mod code;
pub mod collected_images;
pub mod companion_contents;
pub mod companion_headings;
pub mod compile_engine;
pub mod content;
pub mod content_blocks;
pub mod credit;
pub(crate) mod credits;
pub(crate) mod diagnostic_graph;
pub mod diagram_notes;
mod earlier_output;
mod exchange;
pub mod file_release;
pub mod files;
pub(crate) mod footnotes;
pub mod generator_build;
pub mod identity;
pub mod image_data;
pub(crate) mod image_variants;
pub mod job_subject;
pub mod later_links;
pub mod legal_text;
pub mod markdown_html;
pub mod markup;
pub mod model;
pub mod native_typst;
pub(crate) mod nested;
pub mod normative;
pub mod notices;
pub mod ontology_card;
pub mod output_claim;
pub mod owned_file;
pub mod page_route;
pub mod pdf_download;
pub mod pdf_standard;
pub mod people;
pub mod printed_pages;
pub mod project_description;
pub mod provenance;
pub(crate) mod publication;
pub mod publication_date;
pub mod quality;
pub mod rdf_publication;
pub(crate) mod rdf_tables;
pub mod record;
pub mod shared_assets;
pub mod site_bar;
pub mod site_bar_skin;
pub mod site_links;
pub mod social_card;
pub mod staging;
pub(crate) mod table_captions;
mod term_anchors;
mod term_links;
pub(crate) mod typst_breaks;
mod typst_elements;
pub mod typst_markdown;
pub mod unofficial_copy;

pub use {
    model::{BookPublication, PublicationManifest, page_title, title},
    publication::{Publication, PublishOutcome, QUALITY_REPORT},
    rdf_publication::RdfPublication,
    site_bar::{SiteBar, SiteBarVersion},
    site_bar_skin::SiteBarSkin,
};

#[cfg(test)]
mod class_diagram_tests;
