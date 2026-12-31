//! The primary chapters and their sections, read from the engine
//! catalogue in `chapters.ttl`, and the RDF facts that place pages in
//! them. Documentors and the website renderer share this model so a page's
//! chapter is decided once, by RDF, never by its route.
mod catalogue;
mod iri;
mod membership;
mod omitted;
mod route;
mod specified;
#[cfg(test)]
mod tests;

pub use {
    catalogue::{Chapter, ChapterCatalogue, ChapterSection, MAX_CHAPTERS},
    iri::{ChapterIri, ChapterSectionIri},
    membership::{ChapterInventory, Membership},
    omitted::OmittedChapters,
    route::ChapterRoute,
    specified::SpecifiedPages,
};
