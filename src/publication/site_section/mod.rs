//! The primary website sections and their subsections, read from the engine
//! catalogue in `site-sections.ttl`, and the RDF facts that place pages in
//! them. Documentors and the website renderer share this model so a page's
//! section is decided once, by RDF, never by its route.
mod catalogue;
mod iri;
mod membership;
mod route;
#[cfg(test)]
mod tests;

pub(crate) use {
    catalogue::{Section, SectionCatalogue, Subsection},
    iri::{SectionIri, SubsectionIri},
    membership::{Membership, SectionInventory},
    route::SectionRoute,
};
