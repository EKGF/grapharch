//! Vendored ontologies: the known vocabularies GraphArch ships as RDF data
//! ([`Registry`]), the canonical content hash that recognises an identical
//! copy whatever its formatting ([`CanonicalHash`]), and the pure decision
//! whether an ontology found in a repository is vendored or the project's
//! own ([`Provenance`]), which [`ProvenanceRecord`] publishes as RDF.
mod canonical;
mod classification;
mod evidence;
mod family;
mod overrides;
mod record;
mod refresh;
mod registry;
mod registry_read;
mod term_digest;

#[cfg(test)]
mod tests;

pub(crate) use {
    classification::{Provenance, ProvenanceInput, VendoredListing},
    evidence::OntologyEvidence,
    family::FamilyPlacement,
    overrides::{VendoredOntologies, VendoringOverrides},
    record::ProvenanceRecord,
    refresh::refresh,
    registry::Registry,
};
#[cfg(test)]
pub(crate) use {family::VocabularyFamily, term_digest::TermDigests};
