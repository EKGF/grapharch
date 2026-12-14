//! HTML Renderer Suite: one static HTML document of a publication's shared
//! content.

mod document;
mod page;

pub use {document::write, page::STYLE};
