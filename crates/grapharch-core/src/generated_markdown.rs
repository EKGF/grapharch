//! Generated Markdown pages: a documentor writes Markdown, and the
//! Markdown collector supplied by the caller normalizes it into fragments.
use {super::Collector, anyhow::Result, oxrdf::NamedNode};

/// One generated Markdown page and its stable identity.
pub struct GeneratedPage<'a> {
    pub source:   &'a str,
    pub id:       &'a NamedNode,
    pub path:     &'a str,
    pub title:    &'a str,
    pub route:    &'a str,
    pub body:     String,
    pub revision: String,
}

/// Materializes generated Markdown as a collector whose `produce` writes the
/// page's fragments into a documentor's own contribution stream.
pub trait GeneratedMarkdown: Send + Sync {
    /// The collector for one generated page.
    fn page(
        &self,
        project: &str,
        processor: &str,
        page: GeneratedPage<'_>,
    ) -> Result<Box<dyn Collector>>;

    /// The collector for one generated page that is a single topic, whatever
    /// its headings: nothing but the page is documented there, and a website
    /// has room for only so many topics.
    fn whole_page(
        &self,
        project: &str,
        processor: &str,
        page: GeneratedPage<'_>,
    ) -> Result<Box<dyn Collector>>;
}
