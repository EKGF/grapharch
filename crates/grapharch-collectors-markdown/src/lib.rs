//! Markdown Collector Suite: authored Markdown and SPARQL pages, MkDocs and
//! mdBook imports, page navigation, ADRs, abbreviations and authored use
//! cases.

pub mod abbreviations;
pub mod adr;
pub(crate) mod anchors;
pub(crate) mod authored;
pub mod authored_use_cases;
pub(crate) mod badges;
pub(crate) mod figures;
pub(crate) mod includes;
pub(crate) mod inline_icons;
pub(crate) mod markdown_structure;
pub(crate) mod material_blocks;
pub mod mdbook;
pub mod mkdocs;
pub(crate) mod page_presentation;
pub(crate) mod page_regions;
pub mod pages_navigation;
pub(crate) mod repository_sections;
pub(crate) mod route_aliases;

pub use authored::{
    GeneratedMarkdownFiles,
    MarkdownFile,
    RepositoryInput,
    SparqlFile,
};
