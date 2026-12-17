//! OWL 2 structural syntaxes through the Legra codecs
//! (`owl-functional-codec`, `owl-manchester-codec` and `owl-xml-codec`): one
//! event stream over the three readers.
mod error;
mod event;
mod rdf_mapping;
mod reader;
mod writer;

pub use {
    error::OwlCodecError,
    event::OwlEvent,
    rdf_mapping::{Mapped, OwlToRdf, Unmapped},
    reader::{OwlReadBounds, OwlReader},
    writer::OwlWriter,
};

#[cfg(test)]
mod tests;
