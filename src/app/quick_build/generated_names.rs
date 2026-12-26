//! The names of generated specifications. A specification that publication
//! definitions declare keeps its folder beneath `spec/`; one generated from
//! an ontology of the same name gives way.
use {
    super::ontology_home::Readiness,
    grapharch_core::{specs::Specifications, stable_route::OntologySlug},
    std::collections::{BTreeMap, BTreeSet},
};

/// The files with a generated specification, and the folders that declared
/// specifications have.
pub(super) struct GeneratedNames<'a> {
    // bounded: one per collected ontology file.
    generated: BTreeSet<&'a str>,
    // bounded: the declared specifications' editions.
    declared:  BTreeSet<String>,
}

impl<'a> GeneratedNames<'a> {
    pub(super) fn new(
        specifications: &'a BTreeMap<String, Readiness>,
        declared: &Specifications,
    ) -> Self {
        Self {
            generated: specifications
                .iter()
                .filter(|(_, readiness)| {
                    matches!(readiness, Readiness::Ready(_))
                })
                .map(|(relative, _)| relative.as_str())
                .collect(),
            declared:  declared
                .declared_folders()
                .map(str::to_ascii_lowercase)
                .collect(),
        }
    }

    /// Whether the specification generated for `relative` cannot be named
    /// `slug`, since a declared one is.
    pub(super) fn gives_way(
        &self,
        relative: &str,
        slug: &OntologySlug,
    ) -> bool {
        self.generated.contains(relative) && self.is_declared(slug)
    }

    /// Whether a declared specification is named `slug`, without case.
    pub(super) fn is_declared(&self, slug: &OntologySlug) -> bool {
        self.declared.contains(&slug.as_str().to_ascii_lowercase())
    }
}
