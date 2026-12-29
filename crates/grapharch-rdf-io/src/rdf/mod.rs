//! RDF syntaxes through the Legra codecs (`rdf-line-codec`,
//! `rdf-turtle-codec`, `rdf-n3-codec`, `rdf-xml-codec`, `rdf-jsonld-codec`
//! and `rdf-rdfa-codec`): syntax detection, one streaming quad reader, and the
//! single translation between the codecs' structural model and the
//! dataset's Oxigraph terms.
mod content_type;
mod dataset_writer;
mod document;
mod error;
mod failed_line;
mod json_header;
mod lines;
mod n3;
mod n3_writer;
mod prefixes;
mod reader;
mod sniff;
mod statement_lines;
mod syntax;
mod terms;
mod views;
mod writer;

pub use {
    content_type::ContentType,
    dataset_writer::DatasetWriter,
    document::RdfDocument,
    error::RdfCodecError,
    failed_line::FailedLine,
    lines::{NQuadLineWriter, NQuadLines},
    prefixes::Prefixes,
    reader::{QuadReader, ReadBounds},
    sniff::{Head, SourceSyntax},
    statement_lines::{StatementLines, WantedStatement},
    syntax::{OwlSyntax, RdfSyntax},
    terms::TermBridge,
    writer::RdfWriter,
};

#[cfg(test)]
mod dataset_tests;
#[cfg(test)]
mod hostile_tests;
#[cfg(test)]
mod tests;
