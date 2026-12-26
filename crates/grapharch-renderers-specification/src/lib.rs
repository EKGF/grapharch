//! Specification Renderer Suite: standards-style HTML as one document or as
//! component-sized pages with shared family navigation.

mod document;
pub(crate) mod edition_pages;
mod library;
mod native;
mod outline;
pub mod pages;
mod search_metadata;
pub mod shared_assets;
mod toc;

pub use {
    document::{STYLE, write},
    edition_pages::{EditionOutline, edition_outline},
};
