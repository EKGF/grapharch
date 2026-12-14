//! RDF Renderer Suite: one file per declared RDF format of a target, owned
//! inside a destination directory that several file-owning targets may share.

mod file;
mod plan;

pub(in crate::publication::renderers) use file::RdfRenderer;
