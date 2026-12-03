//! Snapshot-scoped logical patterns must cost work proportional to the
//! matched assertions, not to the number of contributions in the snapshot.
//!
//! A zero-configuration build gives every RDF file its own contributions, so
//! a repository with hundreds of RDF files has thousands. Optional and
//! negated logical patterns used to re-enumerate every visible contribution
//! for each outer solution, which made one site-tree query quadratic in the
//! number of files (4 h 17 min for ~500 RDF files).
use {
    super::{Dataset, backend::BackendStore},
    crate::publication::term,
    oxigraph::sparql::{QueryResults, SparqlEvaluator},
    oxrdf::{GraphName, Literal, NamedNode, Quad},
    serde::Deserialize,
};

const PROJECT: &str = "urn:logical-pattern-test:project";

/// One node of Oxigraph's query explanation with evaluation statistics.
#[derive(Deserialize)]
struct PlanNode {
    #[serde(rename = "number of results", default)]
    results:  u64,
    #[serde(default)]
    children: Vec<PlanNode>,
}

impl PlanNode {
    /// Solutions produced by this node and all of its descendants,
    /// including every evaluation of a nested `EXISTS`.
    fn work(&self) -> u64 {
        self.results + self.children.iter().map(Self::work).sum::<u64>()
    }
}

#[derive(Deserialize)]
struct Explanation {
    plan: PlanNode,
}

/// A dataset with one contribution per page, as a zero-configuration build
/// collects one per source file. Every other page has a parent topic and
/// every fourth page is placed in a site subsection.
async fn pages(count: usize) -> anyhow::Result<(Dataset, NamedNode)> {
    let dataset = Dataset::memory()?;
    for index in 0..count {
        let page =
            NamedNode::new(format!("urn:logical-pattern-test:page:{index}"))?;
        let mut quads = vec![
            Quad::new(
                page.clone(),
                NamedNode::new(
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
                )?,
                term("Page"),
                GraphName::DefaultGraph,
            ),
            Quad::new(
                page.clone(),
                term("sourcePath"),
                Literal::new_simple_literal(format!("page-{index:04}.md")),
                GraphName::DefaultGraph,
            ),
        ];
        if index % 2 == 0 {
            quads.push(Quad::new(
                page.clone(),
                term("parentTopic"),
                NamedNode::new("urn:logical-pattern-test:topic")?,
                GraphName::DefaultGraph,
            ));
        }
        if index % 4 == 0 {
            quads.push(Quad::new(
                page.clone(),
                term("siteSubsection"),
                NamedNode::new("urn:logical-pattern-test:subsection")?,
                GraphName::DefaultGraph,
            ));
        }
        let attempt = dataset
            .begin(
                PROJECT,
                &format!("urn:logical-pattern-test:collector:{index}"),
                &format!("page-{index:04}.md"),
                "r1",
            )
            .await?;
        attempt.push(quads).await?;
        attempt.complete().await?;
    }
    let snapshot = dataset.snapshot_for(PROJECT).await?;
    Ok((dataset, snapshot))
}

/// The site-tree query shape: a logical pattern with an optional and a
/// negated logical pattern joined on the outer solution.
fn site_tree_query(snapshot: &NamedNode) -> String {
    let pages = Dataset::logical_pattern(
        snapshot,
        &format!(
            "?page a {} ; {} ?path",
            term("Page"),
            term("sourcePath")
        ),
        0,
    );
    let parent = Dataset::logical_pattern(
        snapshot,
        &format!("?page {} ?parent", term("parentTopic")),
        1,
    );
    let placed = Dataset::logical_pattern(
        snapshot,
        &format!("?page {} ?subsection", term("siteSubsection")),
        2,
    );
    format!(
        "SELECT ?page ?path ?parent WHERE {{ {pages} OPTIONAL {{ {parent} }} \
         FILTER NOT EXISTS {{ {placed} }} }} ORDER BY ?path"
    )
}

/// Rows returned and evaluation work done by the site-tree query.
fn evaluate(
    dataset: &Dataset,
    snapshot: &NamedNode,
) -> anyhow::Result<(usize, u64)> {
    let BackendStore::Embedded(store) = dataset.store.as_ref() else {
        anyhow::bail!("the test dataset is embedded")
    };
    let (results, explanation) = SparqlEvaluator::new()
        .parse_query(&site_tree_query(snapshot))?
        .on_store(store)
        .compute_statistics()
        .explain();
    let QueryResults::Solutions(solutions) = results? else {
        anyhow::bail!("expected solutions")
    };
    let mut rows = 0;
    for solution in solutions {
        solution?;
        rows += 1;
    }
    let mut json = Vec::new();
    explanation.write_in_json(&mut json)?;
    let explanation: Explanation = serde_json::from_slice(&json)?;
    Ok((rows, explanation.plan.work()))
}

#[tokio::test]
async fn optional_and_negated_logical_patterns_scale_linearly_with_contributions()
-> anyhow::Result<()> {
    const SMALL: usize = 32;
    const LARGE: usize = 128;
    let (small, small_snapshot) = pages(SMALL).await?;
    let (large, large_snapshot) = pages(LARGE).await?;
    let (small_rows, small_work) = evaluate(&small, &small_snapshot)?;
    let (large_rows, large_work) = evaluate(&large, &large_snapshot)?;
    assert_eq!(small_rows, SMALL - SMALL / 4);
    assert_eq!(large_rows, LARGE - LARGE / 4);
    // Four times the contributions may cost at most about four times the
    // work; the quadratic plan cost sixteen times as much.
    let growth = large_work as f64 / small_work as f64;
    let contributions = LARGE as f64 / SMALL as f64;
    assert!(
        growth <= contributions * 1.25,
        "site-tree query work grew {growth:.1}x for {contributions:.0}x \
         contributions ({small_work} -> {large_work} solutions)"
    );
    Ok(())
}
