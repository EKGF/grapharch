//! The links of a website that a page-level writer resolves against, without
//! depending on the website renderer that builds them.
use {
    super::model::Plan,
    anyhow::Result,
    oxrdf::NamedNode,
    pulldown_cmark::Event,
};

/// A website's page ownership and link resolution, as the companion book of
/// that website reads them.
pub(in crate::publication::renderers) trait SiteLinks:
    Sync
{
    /// The website page that owns `fragment`.
    fn owner(&self, fragment: &NamedNode) -> Result<NamedNode>;

    /// The Markdown events of `body` as the page owning `fragment` reads them.
    fn markdown_events(
        &self,
        body: &str,
        fragment: &NamedNode,
    ) -> Result<Vec<Event<'static>>>;

    /// Resolve an authored link of `fragment` for the companion book.
    fn pdf_link(
        &self,
        plan: &Plan,
        fragment: &NamedNode,
        value: &str,
    ) -> Result<String>;
}
