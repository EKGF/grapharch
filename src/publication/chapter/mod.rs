//! The primary chapters and their subsections, read from the engine
//! catalogue in `chapters.ttl`, and the RDF facts that place pages in
//! them. Documentors and the website renderer share this model so a page's
//! chapter is decided once, by RDF, never by its route.
mod catalogue;
mod iri;
mod membership;
mod route;
#[cfg(test)]
mod tests;

pub(crate) use {
    catalogue::{Chapter, ChapterCatalogue, Subsection},
    iri::{ChapterIri, SubsectionIri},
    membership::{ChapterInventory, Membership},
    route::ChapterRoute,
};
