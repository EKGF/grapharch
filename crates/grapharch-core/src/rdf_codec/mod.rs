//! RDF syntaxes through the Legra codecs (`rdf-line-codec`,
//! `rdf-turtle-codec`, `rdf-xml-codec`, `rdf-jsonld-codec` and
//! `rdf-rdfa-codec`): syntax detection, one streaming quad reader, and the
//! single translation between the codecs' structural model and the
//! dataset's Oxigraph terms.
mod error;
mod html_worker;
mod reader;
mod sniff;
mod syntax;
mod terms;
mod writer;

pub use {
    error::RdfCodecError,
    reader::{QuadReader, ReadBounds},
    sniff::{Head, SourceSyntax},
    syntax::{OwlSyntax, RdfSyntax},
    terms::TermBridge,
    writer::RdfWriter,
};

#[cfg(test)]
mod tests;
