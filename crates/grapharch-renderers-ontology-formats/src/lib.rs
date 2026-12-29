//! Ontology Formats Renderer Suite: publishes an ontology's original file
//! byte for byte and, beside it, every RDF and OWL 2 serialization the
//! Legra codecs write. OWL 2 syntaxes and RDF meet through
//! `owl-rdf-mapping`; a format the source cannot be written in is left out
//! with a typed reason. A property an ontology annotates with and nothing
//! declares is declared in its OWL 2 formats. It imports only
//! `core`.

mod annotation_use;
mod blank_labels;
mod declarations;
mod format;
mod from_owl;
mod from_rdf;
mod outcome;
mod output;
mod property_logic;
mod reverse;
mod source;
mod typing;
mod vocabulary_terms;

pub use {
    declarations::OntologyDeclarations,
    format::DownloadFormat,
    outcome::{Download, Downloads, SkipReason, Skipped},
    source::OntologySource,
    typing::Refusals,
};

#[cfg(test)]
mod annotation_tests;
#[cfg(test)]
mod tests;
