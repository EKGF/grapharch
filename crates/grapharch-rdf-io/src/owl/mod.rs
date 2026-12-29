//! OWL 2 structural syntaxes through the Legra codecs
//! (`owl-functional-codec`, `owl-manchester-codec`, `owl-xml-codec` and
//! `owl-json-codec`): one event stream over their readers.
mod error;
mod event;
mod json;
mod manchester;
mod rdf_mapping;
mod reader;
mod writer;

pub use {
    error::OwlCodecError,
    event::OwlEvent,
    manchester::DeclaredProperties,
    owl_json_codec::{ImportEntry, ImportLocation},
    owl_manchester_codec::{Deviation, GrammarDeviation},
    rdf_mapping::{Mapped, OwlToRdf, Unmapped},
    reader::{OwlReadBounds, OwlReader},
    writer::OwlWriter,
};

#[cfg(test)]
mod manchester_tests;
#[cfg(test)]
mod tests;
