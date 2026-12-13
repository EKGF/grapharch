//! PDF Renderer Suite: the Typst document of a publication, its cover,
//! software cover and document metadata, compiled to PDF by the engine.

mod cover;
mod document;
mod document_metadata;
mod software_cover;
mod typst;
mod typst_entry;

pub(in crate::publication::renderers) use {
    cover::write_logo,
    document::write,
    typst::{begin_book, close, end, theme},
    typst_entry::{EntryStyle, entry},
};
