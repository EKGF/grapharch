//! The names of properties in the table of a term, linked where a page about
//! the property is known.
use {
    super::annotated_term::{AnnotatedTermDocumentor, code},
    grapharch_core::reference::NamespaceTargets,
    oxrdf::NamedNode,
    std::sync::Arc,
};

impl AnnotatedTermDocumentor {
    /// Link the names of properties: those that the publication documents,
    /// and those with a page among `pages`. The renderer leads the link from
    /// the property's IRI to that page.
    pub fn with_property_links(mut self, pages: Arc<NamespaceTargets>) -> Self {
        self.pages = Some(pages);
        self
    }

    /// The name of `property`. A property without a known page has no link,
    /// because its IRI may lead nowhere.
    pub(crate) fn property(&self, property: &NamedNode) -> String {
        let name = code(&self.compact(property));
        let linked = self.pages.as_ref().is_some_and(|pages| {
            self.documents(property) || pages.covers(property)
        });
        if linked {
            format!("[{name}](<{}>)", property.as_str())
        } else {
            name
        }
    }
}
