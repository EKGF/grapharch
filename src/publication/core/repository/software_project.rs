//! The identity of the software project a repository documents, shared by
//! repository collection and the renderers that link to it.
use {crate::publication::core::dataset::identity, oxrdf::NamedNode};

/// The software project documented by a project.
pub(crate) struct SoftwareProject;

impl SoftwareProject {
    /// The software project documented by `project`.
    pub(crate) fn iri(project: &NamedNode) -> NamedNode {
        identity("software-project", &[project.as_str()])
    }
}
