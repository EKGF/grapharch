//! The identity of the software project a repository documents, shared by
//! repository collection and the renderers that link to it.
use {crate::dataset::identity, oxrdf::NamedNode};

/// The software project documented by a project.
pub struct SoftwareProject;

impl SoftwareProject {
    /// The software project documented by `project`.
    pub fn iri(project: &NamedNode) -> NamedNode {
        identity("software-project", &[project.as_str()])
    }
}
