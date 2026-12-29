//! The banner that every page of a website shows when its project publishes
//! an unofficial copy (`ga:unofficialCopyOf`).
use {
    super::catalog::Catalog,
    anyhow::Result,
    grapharch_core::{dataset::identity, namespace::term, view::RevisionView},
    grapharch_render_engine::{model::Plan, unofficial_copy::UnofficialCopy},
    oxrdf::{NamedNode, Term},
    std::collections::HashMap,
    url::Url,
};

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
        let ontologies = Self::ontologies(plan).await?;
        let mut files = HashMap::new();
        for (id, page) in &catalog.pages {
            if let Some(ontology) = ontologies.get(page.id.as_str()) &&
                let Some(file) =
                    Self::official_file(plan, &page.id, ontology).await?
            {
                files.insert(id.clone(), file);
            }
        }
        Ok(Self(Some(PublishedCopy { of, files })))
    }

    /// The ontology of each page of an ontology, also of one that the website
    /// lists as a copy of a known vocabulary.
    async fn ontologies(plan: &Plan) -> Result<HashMap<String, NamedNode>> {
        let decision = term("provenanceOf");
        let page = term("decidedPage");
        let mut rows = plan
            .source
            .dataset()
            .select(format!(
                "SELECT ?page ?ontology WHERE {{ {} }}",
                plan.source.pattern(
                    &format!("?decision {decision} ?ontology ; {page} ?page"),
                    0
                )
            ))
            .await?;
        // bounded: the website's ontology pages.
        let mut ontologies = HashMap::new();
        while let Some(row) = rows.next().await? {
            if let (Term::NamedNode(page), Term::NamedNode(ontology)) =
                (&row["page"], &row["ontology"])
            {
                ontologies.insert(page.as_str().to_owned(), ontology.clone());
            }
        }
        Ok(ontologies)
    }

    /// The official version of the file that `page` documents: the one web
    /// address that the project states elsewhere as the `dct:source` of its
    /// `ontology`, or else the one that the file states. An unchanged copy
    /// states what its publisher wrote, so the project's own statement comes
    /// first. Of several addresses, none is known to be the right one.
    async fn official_file(
        plan: &Plan,
        page: &NamedNode,
        ontology: &NamedNode,
    ) -> Result<Option<Url>> {
        let path = plan.source.text(page, "sourcePath").await?;
        let collector =
            identity("quick-source", &[plan.project.as_str(), &path]);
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
        let stated = Self::sources(&file, ontology).await?;
        let mut elsewhere = Self::sources(&plan.source, ontology).await?;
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

    /// The distinct sources of `ontology` in `view`.
    async fn sources(
        view: &RevisionView,
        ontology: &NamedNode,
    ) -> Result<Vec<Term>> {
        let source = NamedNode::new_unchecked(SOURCE);
        let mut rows = view.objects_by(ontology, &source).await?;
        let mut sources = Vec::new(); // bounded: MAX_SOURCES.
        while sources.len() < MAX_SOURCES &&
            let Some(row) = rows.next().await?
        {
            if !sources.contains(&row["value"]) {
                sources.push(row["value"].clone());
            }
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
