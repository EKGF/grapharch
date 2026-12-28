//! One thing with a page of its own, whatever its kind.
use {
    super::kind::{ObjectKind, ObjectPart},
    grapharch_core::dataset::identity,
    oxrdf::NamedNode,
};

/// What the page of a thing needs to know about it.
#[derive(Clone, Debug)]
pub struct Object<K> {
    /// The kind of thing it is.
    pub kind:  K,
    /// The IRI of the thing.
    pub iri:   NamedNode,
    /// Its name, as the title of its page.
    pub title: String,
    /// The kind of thing it is, shown beside its title.
    pub badge: Option<String>,
    /// The address of its page.
    pub route: String,
    /// The thing in whose tree its pages are shown.
    pub home:  Option<NamedNode>,
}

impl<K: ObjectKind> Object<K> {
    /// The identity of the page of `part`.
    pub fn page(&self, project: &str, part: K::Part) -> NamedNode {
        Self::page_of(project, self.kind, &self.iri, part)
    }

    /// The identity of the page of `part` of the thing `iri` of `kind`.
    pub fn page_of(
        project: &str,
        kind: K,
        iri: &NamedNode,
        part: K::Part,
    ) -> NamedNode {
        identity(&format!("{}-object-page", K::DOCUMENTOR), &[
            project,
            kind.root(),
            iri.as_str(),
            part.segment(),
        ])
    }
}
