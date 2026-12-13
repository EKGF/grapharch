//! Specification Renderer Suite: standards-style HTML as one document or as
//! component-sized pages with shared family navigation.

mod document;
pub(crate) mod edition_pages;
mod library;
mod native;
mod outline;
pub(in crate::publication::renderers) mod pages;
mod toc;

pub(in crate::publication::renderers) use document::{STYLE, write};
pub(crate) use edition_pages::edition_outline;
