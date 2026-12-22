//! The limits the quick RDF reference keeps to.
use {
    super::subject_bound::SubjectBound,
    grapharch_core::publication_capacity::PublicationCapacity,
    grapharch_documentor_support::prefix_limit::PrefixLimit,
};

/// How many subjects the reference documents, how many distinct prefix
/// bindings its source files may declare and what the website may hold.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ReferenceLimits {
    pub(super) subjects: SubjectBound,
    pub(super) prefixes: PrefixLimit,
    pub(super) capacity: PublicationCapacity,
}
