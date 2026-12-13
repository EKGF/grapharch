//! Render engine: the plan model, Markdown and Typst markup, content, the
//! website, specification, HTML and PDF writers, fonts and assets every
//! renderer shares. Not a suite.

pub(crate) mod abbreviations;
pub(crate) mod appendix;
pub(crate) mod artifact_budget;
pub(crate) mod callouts;
pub(crate) mod class_diagram;
pub(crate) mod code;
pub(crate) mod collected_images;
pub(crate) mod companion_contents;
pub(crate) mod companion_headings;
pub(crate) mod compile_engine;
pub(crate) mod content;
pub(crate) mod content_blocks;
pub(crate) mod cover;
pub(crate) mod credit;
pub(crate) mod credits;
pub(crate) mod diagnostic_graph;
pub(crate) mod diagram_notes;
pub(crate) mod document_metadata;
pub(crate) mod file_release;
pub(crate) mod files;
pub(crate) mod fonts;
pub(crate) mod footnotes;
pub(crate) mod html;
pub(crate) mod identity;
pub(crate) mod image_data;
pub(crate) mod image_variants;
pub(crate) mod job_subject;
pub(crate) mod legal_text;
pub(crate) mod markdown_html;
pub(crate) mod markup;
pub(crate) mod model;
pub(crate) mod native_typst;
pub(crate) mod nested;
pub(crate) mod normative;
pub(crate) mod notices;
pub(crate) mod ontology_card;
pub(crate) mod owned_file;
pub(crate) mod page_route;
pub(crate) mod pdf_download;
pub(crate) mod pdf_standard;
pub(crate) mod people;
pub(crate) mod project_description;
pub(crate) mod provenance;
pub(crate) mod publication;
pub(crate) mod publication_date;
pub(crate) mod quality;
pub(crate) mod rdf_publication;
pub(crate) mod rdf_tables;
pub(crate) mod record;
pub(crate) mod site_bar;
pub(crate) mod site_bar_skin;
pub(crate) mod site_links;
pub(crate) mod software_cover;
pub(crate) mod specification;
pub(crate) mod staging;
pub(crate) mod table_captions;
pub(crate) mod typst;
pub(crate) mod typst_breaks;
pub(crate) mod typst_entry;
pub(crate) mod typst_markdown;
pub(crate) mod website;

pub(crate) use {
    model::title as page_title,
    rdf_publication::RdfPublication,
    specification::edition_pages::edition_outline,
};
pub use {
    model::{BookPublication, PublicationManifest},
    publication::{Publication, PublishOutcome, QUALITY_REPORT},
    site_bar::{SiteBar, SiteBarVersion},
    site_bar_skin::SiteBarSkin,
};
