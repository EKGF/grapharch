//! The limits the quick RDF reference keeps to.
use {
    super::subject_bound::SubjectBound,
    grapharch_documentor_support::prefix_limit::PrefixLimit,
};

/// How many subjects the reference documents and how many distinct prefix
/// bindings its source files may declare.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ReferenceLimits {
    pub(super) subjects: SubjectBound,
    pub(super) prefixes: PrefixLimit,
}
