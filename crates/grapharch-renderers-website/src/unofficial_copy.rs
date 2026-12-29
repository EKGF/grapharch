//! The banner that every page of a website shows when its project publishes
//! an unofficial copy (`ga:unofficialCopyOf`).
use {
    super::catalog::Catalog,
    anyhow::Result,
    grapharch_core::{dataset::Dataset, view::RevisionView},
    grapharch_render_engine::{model::Plan, unofficial_copy::UnofficialCopy},
    oxrdf::{NamedNode, Term},
    std::collections::HashMap,
    url::Url,
};

const ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const SOURCE: &str = "http://purl.org/dc/terms/source";
/// The most sources of one ontology that are compared.
const MAX_SOURCES: usize = 64;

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

    /// The official version of the file that `collector` read: the one web
    /// address that the project states elsewhere as the `dct:source` of the
    /// file's ontology, or else the one that the file states. An unchanged
    /// copy states what its publisher wrote, so the project's own statement
    /// comes first. Of several addresses, none is known to be the right one.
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
        let ontology =
            file.contribution_pattern(&format!("?ontology a <{ONTOLOGY}>"), 0);
        let source = format!("?ontology <{SOURCE}> ?source");
        let stated = Self::sources(
            dataset,
            &format!(
                "{ontology} {}",
                file.contribution_pattern(&source, 1)
            ),
        )
        .await?;
        let mut elsewhere = Self::sources(
            dataset,
            &format!("{ontology} {}", plan.source.pattern(&source, 1)),
        )
        .await?;
        elsewhere.retain(|source| !stated.contains(source));
        let sources = if elsewhere.is_empty() {
            stated
        } else {
            elsewhere
        };
        Ok(match sources.as_slice() {
            [source] => Self::web_address(source),
            _ => None,
        })
    }

    /// The distinct sources that `pattern` finds, as far as it matters
    /// whether there is one.
    async fn sources(dataset: &Dataset, pattern: &str) -> Result<Vec<Term>> {
        let mut rows = dataset
            .select(format!(
                "SELECT DISTINCT ?source WHERE {{ {pattern} }} LIMIT \
                 {MAX_SOURCES}"
            ))
            .await?;
        let mut sources = Vec::new(); // bounded: MAX_SOURCES.
        while let Some(row) = rows.next().await? {
            sources.push(row["source"].clone());
        }
        Ok(sources)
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
