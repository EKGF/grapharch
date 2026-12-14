//! HTML Renderer Suite: one static HTML document of a publication's shared
//! content.

mod document;
mod page;

pub(in crate::publication::renderers) use {document::write, page::STYLE};
