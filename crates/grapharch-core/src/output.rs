//! What a build publishes: the kinds of output, the address of each beneath
//! the output directory, and the IRI by which RDF can name it.
mod address;
mod iri;
mod kind;
mod planned;
pub use {
    address::OutputAddress,
    iri::OutputIri,
    kind::OutputKind,
    planned::OUTPUT_PLANNER,
};
