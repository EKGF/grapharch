//! Markdown Collector Suite: authored Markdown and SPARQL pages, MkDocs and
//! mdBook imports, page navigation, ADRs, abbreviations and authored use
//! cases.

pub(crate) mod abbreviations;
pub(crate) mod adr;
pub(crate) mod anchors;
pub(crate) mod authored;
pub(crate) mod authored_use_cases;
pub(crate) mod badges;
pub(crate) mod figures;
pub(crate) mod includes;
pub(crate) mod inline_icons;
pub(crate) mod markdown_structure;
pub(crate) mod material_blocks;
pub(crate) mod mdbook;
pub(crate) mod mkdocs;
pub(crate) mod page_presentation;
pub(crate) mod page_regions;
pub(crate) mod pages_navigation;
pub(crate) mod repository_sections;

pub(crate) use authored::{GeneratedMarkdownFiles, RepositoryInput};
pub use authored::{MarkdownFile, SparqlFile};
