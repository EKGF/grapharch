//! Renderer registry: the publication runtime, which hands each resolved plan
//! to the renderer suite its renderer kind maps to, and the RDF and PDF file
//! targets that own only their named files.

pub(crate) mod book_entry;
pub(crate) mod paired_pdf;
pub(crate) mod pdf_file;
pub(crate) mod publish;
pub(crate) mod publisher;
pub(crate) mod rdf_file;
pub(crate) mod rdf_plan;
pub(crate) mod suite;

pub(crate) use book_entry::{
    book_compiler_fingerprint,
    compile_book,
    prepare_book_worker,
};
pub use {
    crate::publication::renderers::engine::{
        Publication,
        PublishOutcome,
        QUALITY_REPORT,
    },
    pdf_file::typst_source,
    publisher::Publisher,
};
