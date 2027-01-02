//! Markdown Collector Suite: authored Markdown and SPARQL pages, MkDocs and
//! mdBook imports, page navigation, ADRs and abbreviations.

pub mod abbreviations;
pub mod adr;
pub(crate) mod anchors;
pub(crate) mod authored;
mod authored_slips;
pub(crate) mod badges;
pub(crate) mod figures;
mod frontmatter;
mod html_links;
mod import_refinement;
mod includes;
pub(crate) mod inline_icons;
pub(crate) mod markdown_structure;
pub(crate) mod material_blocks;
pub mod mdbook;
mod mdx_issues;
pub mod mkdocs;
mod notation;
mod page_head;
mod page_identifiers;
pub(crate) mod page_presentation;
pub(crate) mod page_regions;
pub mod pages_navigation;
pub(crate) mod repository_sections;
pub(crate) mod route_aliases;

pub use {
    authored::{
        GeneratedMarkdownFiles,
        MarkdownFile,
        RepositoryInput,
        SparqlFile,
    },
    import_refinement::ImportRefinement,
    notation::MarkdownNotation,
    page_head::{Exclusion, PageHead, SiteFrontmatter},
    page_identifiers::PageIdentifiers,
};
