#![doc = include_str!("../README.md")]
//! One page per RDF file, documenting the named typed subjects that it
//! contributes first, with more pages beneath it when they do not fit.
mod alias_page;
mod foreign_terms;
mod model_indexes;
mod model_kind;
mod page;
mod page_fit;
mod page_limits;
mod page_measure;
mod page_opening;
mod page_parts;
mod page_writer;
mod reference_limits;
mod sources;
mod subject_bound;
mod thing_texts;
mod topics;

#[cfg(test)]
mod tests;

pub use {
    alias_page::AliasPage,
    foreign_terms::ForeignTerms,
    model_indexes::ModelIndexes,
    model_kind::ModelKind,
    page::PageHome,
    page_limits::RdfPageLimits,
    page_opening::PageOpening,
    reference_limits::ReferenceLimits,
    sources::{CollectedFile, RdfSource, RdfSources},
    subject_bound::SubjectBound,
    thing_texts::WrittenThings,
    topics::Topics,
};
