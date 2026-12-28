//! The banner that every page of a website shows when its project publishes
//! an unofficial copy (`ga:unofficialCopyOf`).
use {
    super::catalog::Catalog,
    anyhow::Result,
    grapharch_core::view::RevisionView,
    grapharch_render_engine::{model::Plan, unofficial_copy::UnofficialCopy},
    oxrdf::{NamedNode, Term},
    std::collections::HashMap,
    url::Url,
};

/// The copy that a website publishes, if it is one.
pub(super) struct CopyBanner(Option<PublishedCopy>);

struct PublishedCopy {
    of:    UnofficialCopy,
    /// The official version of the file that a page documents, by page.
    // bounded: the website's ontology pages.
    files: HashMap<String, Url>,
}

impl CopyBanner {
    pub(super) const CSS: &str = UnofficialCopy::CSS;

    pub(super) async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let Some(of) = UnofficialCopy::read(plan).await? else {
            return Ok(Self(None));
        };
        let mut files = HashMap::new();
        for (id, page) in &catalog.pages {
            if page.asset {
                continue;
            }
            if let Some(Term::NamedNode(collector)) = plan
                .source
                .optional(&page.id, "ontologyDownloadSource")
                .await? &&
                let Some(file) =
                    Self::official_file(plan, &collector).await?
            {
                files.insert(id.clone(), file);
            }
        }
        Ok(Self(Some(PublishedCopy { of, files })))
    }

    /// The one web address that the ontology collected by `collector` states
    /// as its `dct:source`. With several, none of them is known to be the
    /// official version of the file.
    async fn official_file(
        plan: &Plan,
        collector: &NamedNode,
    ) -> Result<Option<Url>> {
        let dataset = plan.source.dataset();
        let file = RevisionView::new(
            dataset.clone(),
            dataset
                .snapshot_for_processor(
                    plan.project.as_str(),
                    collector.as_str(),
                )
                .await?,
        );
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?source WHERE {{ {} {} }} LIMIT 2",
                file.contribution_pattern(
                    "?ontology a <http://www.w3.org/2002/07/owl#Ontology>",
                    0
                ),
                file.contribution_pattern(
                    "?ontology <http://purl.org/dc/terms/source> ?source",
                    1
                )
            ))
            .await?;
        let first = rows.next().await?.map(|row| row["source"].clone());
        if rows.next().await?.is_some() {
            return Ok(None);
        }
        Ok(first.as_ref().and_then(Self::web_address))
    }

    /// Ontologies state an address as an IRI or as text.
    fn web_address(source: &Term) -> Option<Url> {
        let address = match source {
            Term::NamedNode(node) => node.as_str(),
            Term::Literal(text) => text.value(),
            _ => return None,
        };
        Url::parse(address)
            .ok()
            .filter(|url| matches!(url.scheme(), "https" | "http"))
    }

    /// The banner of the page `id`; nothing for an original work.
    pub(super) fn html(&self, id: &str) -> String {
        self.0
            .as_ref()
            .map(|copy| copy.of.aside(copy.files.get(id)))
            .unwrap_or_default()
    }

    /// The banner of a page without the website's stylesheet.
    pub(super) fn standalone(&self) -> String {
        self.0
            .as_ref()
            .map(|copy| copy.of.html(None))
            .unwrap_or_default()
    }
}
