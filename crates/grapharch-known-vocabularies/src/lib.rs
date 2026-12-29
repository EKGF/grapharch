//! Vendored ontologies: the known vocabularies GraphArch ships as RDF data
//! (`Registry`), the canonical content hash that recognises an identical
//! copy whatever its formatting (`CanonicalHash`), and the pure decision
//! whether an ontology found in a repository is vendored or the project's
//! own (`Provenance`), which `ProvenanceRecord` publishes as RDF.
mod canonical;
mod classification;
mod evidence;
mod family;
mod overrides;
mod record;
#[cfg(feature = "refresh")]
mod refresh;
mod registry;
mod registry_read;
mod term_digest;

#[cfg(test)]
mod tests;

#[cfg(feature = "refresh")]
pub use refresh::{Refreshed, refresh};
#[cfg(test)]
pub(crate) use term_digest::TermDigests;
pub use {
    classification::{Provenance, ProvenanceInput, VendoredListing},
    evidence::OntologyEvidence,
    family::{FamilyPlacement, VocabularyFamily},
    overrides::{VendoredOntologies, VendoringOverrides},
    record::ProvenanceRecord,
    registry::{ONTOLOGY_FILES, Registry},
};
