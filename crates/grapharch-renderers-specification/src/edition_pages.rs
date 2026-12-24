//! The top-level pages of a paginated specification edition, so a website
//! can list them before the edition is rendered.
use {
    super::pages,
    anyhow::Result,
    grapharch_core::{dataset::Dataset, resolved_plan::ResolvedPlan},
    grapharch_render_engine::{
        collected_images::Images,
        model::Plan,
        page_route::PageRoute,
    },
    oxrdf::NamedNode,
};

/// One top-level page of a paginated specification.
#[derive(Clone, Debug)]
pub struct EditionPage {
    pub title:    String,
    /// The page's folder relative to the edition root, ending in `/`.
    pub folder:   String,
    /// The `owl:Ontology` the page documents, if it is an ontology's
    /// chapter.
    pub ontology: Option<NamedNode>,
}

/// What a website lists of one rendered specification edition.
#[derive(Clone, Debug)]
pub struct EditionOutline {
    /// The edition's title.
    pub title:    String,
    /// The top-level pages, other than the home page, of a paginated
    /// edition, in document order; empty for a single-page edition.
    // bounded: the specification page budget.
    pub pages: Vec<EditionPage>,
    /// The one `owl:Ontology` the edition documents, if exactly one.
    pub ontology: Option<NamedNode>,
}

/// Outline the edition that `plan` renders.
pub async fn edition_outline(
    dataset: Dataset,
    plan: ResolvedPlan,
    paginated: bool,
) -> Result<EditionOutline> {
    let mut plan = Plan::read(dataset, plan).await?;
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?ontology WHERE {{ {} FILTER(isIRI(?ontology)) \
             }} LIMIT 2",
            plan.source.pattern(
                "?ontology a <http://www.w3.org/2002/07/owl#Ontology>",
                0
            )
        ))
        .await?;
    let mut ontologies = Vec::new(); // bounded: LIMIT 2.
    while let Some(row) = rows.next().await? {
        if let oxrdf::Term::NamedNode(ontology) = &row["ontology"] {
            ontologies.push(ontology.clone());
        }
    }
    let ontology = (ontologies.len() == 1).then(|| ontologies.remove(0));
    if !paginated {
        return Ok(EditionOutline {
            title: plan.title.clone(),
            pages: Vec::new(),
            ontology,
        });
    }
    // The outline renders the pages' Markdown, whose images only this index
    // resolves; a plan is read without it.
    plan.images = Images::read(&plan).await?;
    let catalog = pages::catalog(&plan).await?;
    let mut pages = Vec::new(); // bounded: the specification page budget.
    for page in catalog
        .pages
        .into_iter()
        .filter(|page| page.parent.is_none())
    {
        let PageRoute::Page(slug) = &page.route else {
            continue
        };
        let mut ontology = None;
        for subject in &page.subjects {
            if ontology.is_some() {
                break;
            }
            let mut rows = plan
                .dataset
                .select(format!(
                    "SELECT ?type WHERE {{ {} FILTER(?type = \
                     <http://www.w3.org/2002/07/owl#Ontology>) }} LIMIT 1",
                    plan.source.pattern(&format!("{subject} a ?type"), 0)
                ))
                .await?;
            if rows.next().await?.is_some() {
                ontology = Some(subject.clone());
            }
        }
        pages.push(EditionPage {
            title: page.title,
            folder: format!("{slug}/"),
            ontology,
        });
    }
    Ok(EditionOutline { title: plan.title.clone(), pages, ontology })
}
