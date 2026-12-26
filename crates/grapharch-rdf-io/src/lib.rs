//! How GraphArch reads and writes RDF and OWL: every syntax streams through
//! the published `rdf-*-codec` and `owl-*-codec` crates, which do the
//! parsing and writing. This crate adds syntax detection, one reader and
//! writer interface, and the translation to the dataset's Oxigraph terms.
//! No other crate of the workspace parses or writes RDF.
mod limits;
pub mod owl;
pub mod rdf;

pub use limits::MAX_RDF_BYTES;
