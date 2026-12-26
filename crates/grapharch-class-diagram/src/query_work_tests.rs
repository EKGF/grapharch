//! The queries behind a diagram must cost work proportional to what they
//! find, not to the size of the dataset.
use {
    grapharch_core::dataset::Dataset,
    oxrdf::{GraphName, Literal, NamedNode, Quad},
};

const PROJECT: &str = "urn:class-diagram-test:project";

/// A dataset with `count` contributions of one unrelated fact each, as a
/// zero-configuration build collects one contribution per source file.
async fn contributions(count: usize) -> anyhow::Result<Dataset> {
    let dataset = Dataset::memory()?;
    for index in 0..count {
        let attempt = dataset
            .begin(
                PROJECT,
                &format!("urn:class-diagram-test:collector:{index}"),
                &format!("page-{index:04}.md"),
                "r1",
            )
            .await?;
        attempt
            .push(vec![Quad::new(
                NamedNode::new(format!("urn:class-diagram-test:page:{index}"))?,
                NamedNode::new("urn:class-diagram-test:path")?,
                Literal::new_simple_literal(format!("page-{index:04}.md")),
                GraphName::DefaultGraph,
            )])
            .await?;
        attempt.complete().await?;
    }
    Ok(dataset)
}

#[tokio::test]
async fn disjoint_siblings_are_found_without_reading_every_subclass()
-> anyhow::Result<()> {
    const OWL: &str = "http://www.w3.org/2002/07/owl#";
    const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    let node = |name: &str| {
        NamedNode::new_unchecked(format!("urn:class-diagram-test:{name}"))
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
        let snapshot = dataset.snapshot_for(PROJECT).await?;
        let (rows, cost) = dataset.rows_and_work(&format!(
            "SELECT DISTINCT ?s ?o WHERE {{ {} }}",
            Dataset::logical_pattern(
                &snapshot,
                &crate::siblings::pattern(&node("class:0")),
                0,
            )
        ))?;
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
        NamedNode::new_unchecked(format!("urn:class-diagram-test:{name}"))
    };
    let subclass = NamedNode::new_unchecked(
        "http://www.w3.org/2000/01/rdf-schema#subClassOf",
    );
    let mut work = Vec::new(); // bounded: two datasets.
    for count in [32, 2048] {
        let dataset = contributions(count).await?;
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
        let view =
            grapharch_core::view::RevisionView::new(dataset.clone(), snapshot);
        let facts = [("a", "b"), ("b", "c"), ("a", "c")].map(|(s, o)| {
            (
                0,
                node(s).into(),
                subclass.clone().into(),
                node(o).into(),
            )
        });
        let query = crate::origin::query(&view, &facts);
        // Only that a is a kind of c is inferred.
        let (rows, cost) = dataset.rows_and_work(&query)?;
        assert_eq!(rows, 1);
        work.push(cost);
    }
    assert!(
        work[1] < work[0] * 2,
        "sixty-four times the contributions cost {work:?} solutions"
    );
    Ok(())
}
