//! What the use case collectors and documentors agree on.
use {crate::dataset::identity, oxrdf::NamedNode};

/// The one dataset that holds every use case file of `project`.
pub fn dataset_iri(project: &str) -> NamedNode {
    identity("use-case-dataset", &[project])
}
