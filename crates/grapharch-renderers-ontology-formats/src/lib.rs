//! Ontology Formats Renderer Suite: publishes an ontology's original file
//! byte for byte and, beside it, every RDF and OWL 2 serialization the
//! Legra codecs write. OWL 2 syntaxes and RDF meet through
//! `owl-rdf-mapping`; a format the source cannot be written in is left out
//! with a typed reason. It imports only `core`.

mod declarations;
mod format;
mod from_owl;
mod from_rdf;
mod outcome;
mod output;
mod reverse_worker;
mod source;

pub use {
    declarations::OntologyDeclarations,
    format::DownloadFormat,
    outcome::{Download, Downloads, SkipReason, Skipped},
    source::OntologySource,
};

#[cfg(test)]
mod tests;
