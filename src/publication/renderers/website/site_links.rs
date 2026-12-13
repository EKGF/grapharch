//! The website catalogue as the site links a companion book resolves against.
use {
    super::Catalog,
    crate::publication::renderers::engine::{
        model::Plan,
        site_links::SiteLinks,
    },
    anyhow::Result,
    oxrdf::NamedNode,
    pulldown_cmark::Event,
};

impl SiteLinks for Catalog {
    fn owner(&self, fragment: &NamedNode) -> Result<NamedNode> {
        Catalog::owner(self, fragment)
    }

    fn markdown_events(
        &self,
        body: &str,
        fragment: &NamedNode,
    ) -> Result<Vec<Event<'static>>> {
        Catalog::markdown_events(self, body, fragment)
    }

    fn pdf_link(
        &self,
        plan: &Plan,
        fragment: &NamedNode,
        value: &str,
    ) -> Result<String> {
        Catalog::pdf_link(self, plan, fragment, value)
    }
}
