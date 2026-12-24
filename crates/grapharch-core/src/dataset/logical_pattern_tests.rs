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
    crate::namespace::term,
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
/// every fourth page is placed in a site section.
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
                term("section"),
                NamedNode::new("urn:logical-pattern-test:section")?,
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
        &format!("?page {} ?section", term("section")),
        2,
    );
    format!(
        "SELECT ?page ?path ?parent WHERE {{ {pages} OPTIONAL {{ {parent} }} \
         FILTER NOT EXISTS {{ {placed} }} }} ORDER BY ?path"
    )
}

/// Rows returned and evaluation work done by `query`.
fn evaluate(dataset: &Dataset, query: &str) -> anyhow::Result<(usize, u64)> {
    let BackendStore::Embedded(store) = dataset.store.as_ref() else {
        anyhow::bail!("the test dataset is embedded")
    };
    let (results, explanation) = SparqlEvaluator::new()
        .parse_query(query)?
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
    let (small_rows, small_work) =
        evaluate(&small, &site_tree_query(&small_snapshot))?;
    let (large_rows, large_work) =
        evaluate(&large, &site_tree_query(&large_snapshot))?;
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

#[tokio::test]
async fn reading_one_source_does_not_depend_on_the_other_sources()
-> anyhow::Result<()> {
    let mut work = Vec::new(); // bounded: two datasets.
    for count in [32, 128] {
        let (dataset, _) = pages(count).await?;
        let source = dataset
            .snapshot_for_processor(
                PROJECT,
                "urn:logical-pattern-test:collector:4",
            )
            .await?;
        let query =
            |pattern: String| format!("SELECT ?s ?kind WHERE {{ {pattern} }}");
        let (rows, cost) = evaluate(
            &dataset,
            &query(Dataset::contribution_pattern(
                &source,
                "?s a ?kind",
                0,
            )),
        )?;
        let (expected, _) = evaluate(
            &dataset,
            &query(Dataset::logical_pattern(&source, "?s a ?kind", 0)),
        )?;
        assert_eq!((rows, expected), (1, 1));
        work.push(cost);
    }
    assert_eq!(work[0], work[1]);
    Ok(())
}

#[tokio::test]
async fn disjoint_siblings_are_found_without_reading_every_subclass()
-> anyhow::Result<()> {
    const OWL: &str = "http://www.w3.org/2002/07/owl#";
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    let node = |name: &str| {
        NamedNode::new_unchecked(format!("urn:logical-pattern-test:{name}"))
    };
    let mut work = Vec::new(); // bounded: two datasets.
    for classes in [50, 800] {
        let dataset = Dataset::memory()?;
        let mut quads = Vec::new(); // bounded: the classes above.
        let mut state = |s: &str, p: String, o: NamedNode| {
            quads.push(Quad::new(
                node(s),
                NamedNode::new_unchecked(p),
                o,
                GraphName::DefaultGraph,
            ));
        };
        for class in 0..classes {
            state(
                &format!("class:{class}"),
                "http://www.w3.org/2000/01/rdf-schema#subClassOf".into(),
                node(&format!("parent:{}", class % 10)),
            );
        }
        // Classes 0 and 10 share a parent; class 1 has another.
        state(
            "class:0",
            format!("{OWL}disjointWith"),
            node("class:1"),
        );
        state(
            "all",
            format!("{RDF}type"),
            NamedNode::new_unchecked(format!("{OWL}AllDisjointClasses")),
        );
        state("all", format!("{OWL}members"), node("cell:0"));
        state("cell:0", format!("{RDF}first"), node("class:0"));
        state("cell:0", format!("{RDF}rest"), node("cell:1"));
        state("cell:1", format!("{RDF}first"), node("class:10"));
        let attempt = dataset.begin(PROJECT, "urn:c", "s", "r1").await?;
        for chunk in quads.chunks(100) {
            attempt.push(chunk.to_vec()).await?;
        }
        attempt.complete().await?;
        let snapshot = dataset.snapshot_collected_only(PROJECT).await?;
        let (rows, cost) = evaluate(
            &dataset,
            &format!(
                "SELECT DISTINCT ?s ?o WHERE {{ {} }}",
                Dataset::logical_pattern(
                    &snapshot,
                    &crate::class_diagram::siblings::pattern(&node("class:0")),
                    0,
                )
            ),
        )?;
        assert_eq!(rows, 1);
        work.push(cost);
    }
    assert!(
        work[1] < work[0] * 2,
        "sixteen times the classes cost {work:?} solutions"
    );
    Ok(())
}

#[tokio::test]
async fn the_origin_of_a_fact_is_found_without_reading_every_contribution()
-> anyhow::Result<()> {
    let node = |name: &str| {
        NamedNode::new_unchecked(format!("urn:logical-pattern-test:{name}"))
    };
    let subclass = NamedNode::new_unchecked(
        "http://www.w3.org/2000/01/rdf-schema#subClassOf",
    );
    let mut work = Vec::new(); // bounded: two datasets.
    for count in [32, 256] {
        let (dataset, _) = pages(count).await?;
        let attempt = dataset.begin(PROJECT, "urn:c", "classes", "r1").await?;
        let fact = |s: &str, o: &str| {
            Quad::new(
                node(s),
                subclass.clone(),
                node(o),
                GraphName::DefaultGraph,
            )
        };
        attempt.push(vec![fact("a", "b"), fact("b", "c")]).await?;
        attempt.complete().await?;
        let snapshot = dataset.snapshot_for(PROJECT).await?;
        let view = crate::view::RevisionView::new(dataset.clone(), snapshot);
        let facts = [("a", "b"), ("b", "c"), ("a", "c")].map(|(s, o)| {
            (
                0,
                node(s).into(),
                subclass.clone().into(),
                node(o).into(),
            )
        });
        let query = crate::class_diagram::origin::query(&view, &facts);
        // Only that a is a kind of c is inferred.
        let (rows, cost) = evaluate(&dataset, &query)?;
        assert_eq!(rows, 1);
        work.push(cost);
    }
    assert!(
        work[1] <= work[0] + 8,
        "eight times the contributions cost {work:?} solutions"
    );
    Ok(())
}
