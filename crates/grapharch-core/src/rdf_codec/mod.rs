//! RDF syntaxes through the Legra codecs (`rdf-line-codec`,
//! `rdf-turtle-codec`, `rdf-xml-codec`, `rdf-jsonld-codec` and
//! `rdf-rdfa-codec`): syntax detection, one streaming quad reader, and the
//! single translation between the codecs' structural model and the
//! dataset's Oxigraph terms. N3, which no Legra codec reads, stays behind
//! the same reader in one module.
mod dataset_writer;
mod document;
mod error;
mod json_header;
mod lines;
mod n3;
mod prefixes;
mod reader;
mod sniff;
mod syntax;
mod terms;
mod views;
mod writer;

pub(crate) use lines::{NQuadLineWriter, NQuadLines};
pub use {
    dataset_writer::DatasetWriter,
    document::RdfDocument,
    error::RdfCodecError,
    prefixes::Prefixes,
    reader::{QuadReader, ReadBounds},
    sniff::{Head, SourceSyntax},
    syntax::{OwlSyntax, RdfSyntax},
    terms::TermBridge,
    writer::RdfWriter,
};

#[cfg(test)]
mod dataset_tests;
#[cfg(test)]
mod tests;
