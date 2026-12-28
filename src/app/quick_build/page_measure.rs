//! How much of each page, and of the website, everything but the subjects of
//! RDF files takes.
use {
    super::rdf_page::RdfPage,
    anyhow::Result,
    grapharch_class_diagram::TextSize,
    grapharch_core::{
        anchor,
        dataset::Dataset,
        namespace::term,
        view::RevisionView,
    },
    oxrdf::{NamedNode, Term},
    std::collections::{HashMap, HashSet},
};

/// The size of one page's other content.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Measure {
    pub(super) size:    TextSize,
    /// Explicit anchors, of which a page may have as many as subjects.
    pub(super) anchors: usize,
}

/// The size of the other content of the website and of each RDF page.
#[derive(Debug, Default)]
pub(super) struct PageMeasures {
    // bounded: one per page with RDF subjects.
    pages:              HashMap<NamedNode, Measure>,
    /// The stored size of all of it.
    pub(super) bytes:   usize,
    pub(super) entries: usize,
}

impl PageMeasures {
    /// Measure what the website shows beside the subjects of `pages`.
    pub(super) async fn read(
        dataset: &Dataset,
        project: &NamedNode,
        pages: &[RdfPage],
    ) -> Result<Self> {
        let view = RevisionView::new(
            dataset.clone(),
            dataset.snapshot_for(project.as_str()).await?,
        );
        // bounded: the entries of one website.
        let subjects: HashSet<NamedNode> = pages
            .iter()
            .flat_map(|page| page.fragments(project))
            .collect();
        // A page and its topics have different contributors, so each fact
        // is a pattern of its own.
        let topics = [
            format!("?page a {}", term("Page")),
            format!("?page {} ?topic", term("topic")),
            format!("?topic {} ?fragment", term("fragment")),
        ]
        .into_iter()
        .zip(3_u16..)
        .map(|(fact, index)| view.pattern(&fact, index))
        .collect::<Vec<_>>() // bounded: three facts.
        .join(" ");
        let assets =
            view.pattern(&format!("?fragment a {}", term("TextAsset")), 1);
        let body =
            view.pattern(&format!("?fragment {} ?body", term("body")), 2);
        // Each branch looks up its own bodies: joined to the union, every body
        // is compared with every fragment.
        let mut rows = dataset
            .select(format!(
                "SELECT ?page ?fragment ?body WHERE {{ {{ {topics} {body} }} \
                 UNION {{ {assets} {body} BIND(?fragment AS ?page) }} }}"
            ))
            .await?;
        let mut measures = Self::default();
        // Each body is measured as it streams.
        while let Some(row) = rows.next().await? {
            let (
                Term::NamedNode(page),
                Term::NamedNode(fragment),
                Term::Literal(body),
            ) = (&row["page"], &row["fragment"], &row["body"])
            else {
                anyhow::bail!("a page's fragment must have a literal body")
            };
            if subjects.contains(fragment) {
                continue;
            }
            measures.add(page, Measure {
                size:    TextSize::of(body.value()),
                anchors: body.value().matches(anchor::PREFIX).count(),
            });
        }
        let own: HashSet<_> =
            pages.iter().map(|page| &page.home.page).collect();
        measures.pages.retain(|page, _| own.contains(page));
        Ok(measures)
    }

    /// Count one fragment of `page`.
    pub(super) fn add(&mut self, page: &NamedNode, fragment: Measure) {
        self.bytes += fragment.size.stored;
        self.entries += 1;
        let page = self.pages.entry(page.clone()).or_default();
        page.size += fragment.size;
        page.anchors += fragment.anchors;
    }

    /// The other content of `page`.
    pub(super) fn page(&self, page: &NamedNode) -> Measure {
        self.pages.get(page).copied().unwrap_or_default()
    }
}
