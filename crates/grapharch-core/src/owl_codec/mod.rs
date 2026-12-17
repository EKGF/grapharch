//! OWL 2 structural syntaxes through the Legra codecs
//! (`owl-functional-codec`, `owl-manchester-codec` and `owl-xml-codec`): one
//! event stream over the three readers.
mod error;
mod event;
mod reader;

pub use {
    error::OwlCodecError,
    event::OwlEvent,
    reader::{OwlReadBounds, OwlReader},
};

#[cfg(test)]
mod tests;
