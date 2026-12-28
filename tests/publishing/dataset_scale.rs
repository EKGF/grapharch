//! Completing a contribution again for the same input revision compares it
//! with the active one.
use {
    grapharch_core::dataset::Dataset,
    oxigraph::model::{Literal, NamedNode, Quad},
};

/// `count` quads, four in each original graph named after `graph`, as a
/// documentor writes a few statements into a graph per page or fragment.
fn quads(count: usize, graph: &str) -> anyhow::Result<Vec<Quad>> {
    (0..count)
        .map(|index| {
            Ok(Quad::new(
                NamedNode::new(format!("urn:subject:{index}"))?,
                NamedNode::new("urn:predicate")?,
                Literal::new_simple_literal(format!("value {index}")),
                NamedNode::new(format!("{graph}:{}", index / 4))?,
            ))
        })
        .collect()
}

#[tokio::test]
async fn a_repeat_that_drops_or_moves_content_is_rejected() -> anyhow::Result<()>
{
    for (first, second) in [
        // The repeat lacks one quad.
        (
            quads(3, "urn:original-graph")?,
            quads(2, "urn:original-graph")?,
        ),
        // The same triples, in another original graph.
        (
            quads(2, "urn:original-graph")?,
            quads(2, "urn:other-graph")?,
        ),
    ] {
        let dataset = Dataset::memory()?;
        for (index, contribution) in [first, second].into_iter().enumerate() {
            let attempt = dataset
                .begin(
                    "urn:project:test",
                    "urn:collector:a",
                    "source",
                    "r1",
                )
                .await?;
            attempt.push(contribution).await?;
            let completed = attempt.complete().await;
            assert_eq!(completed.is_ok(), index == 0, "{completed:?}");
        }
    }
    Ok(())
}
