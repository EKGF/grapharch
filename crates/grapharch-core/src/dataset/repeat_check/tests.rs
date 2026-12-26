use {
    super::*,
    crate::dataset::Dataset,
    oxrdf::{GraphName, Literal},
};

/// `count` quads, four in each original graph, as a documentor writes a few
/// statements into a graph per page or fragment.
fn quads(count: usize) -> anyhow::Result<Vec<Quad>> {
    (0..count)
        .map(|index| {
            Ok(Quad::new(
                NamedNode::new(format!("urn:subject:{index}"))?,
                NamedNode::new("urn:predicate")?,
                Literal::new_simple_literal(format!("value {index}")),
                GraphName::NamedNode(NamedNode::new(format!(
                    "urn:original-graph:{}",
                    index / 4
                ))?),
            ))
        })
        .collect()
}

/// The reads that compare a contribution of `count` quads with its repeat.
async fn reads(count: usize) -> anyhow::Result<u64> {
    let dataset = Dataset::memory()?;
    let mut attempts = Vec::new(); // bounded: the contribution and its repeat.
    for _ in 0..2 {
        let attempt = dataset
            .begin("urn:project", "urn:collector", "source", "r1")
            .await?;
        for chunk in quads(count)?.chunks(256) {
            attempt.push(chunk.to_vec()).await?;
        }
        attempts.push(attempt);
    }
    dataset
        .run(move |store| {
            let reads = Cell::new(0);
            store.transaction::<_, io::Error>(|transaction| {
                let comparison = Comparison::new(&transaction);
                assert!(!comparison.differ(&attempts[0].id, &attempts[1].id)?);
                reads.set(comparison.reads.get());
                Ok(())
            })?;
            Ok(reads.get())
        })
        .await
}

/// Large vocabularies repeat this comparison for every collector of every
/// build.
#[tokio::test]
async fn repeat_completion_cost_grows_linearly() -> anyhow::Result<()> {
    let (small, large) = (reads(256).await?, reads(4096).await?);
    assert!(small >= 2 * 2 * 256, "{small} reads");
    // Sixteen times the content; quadratic growth costs 256 times as much.
    assert!(large <= small * 17, "{small} -> {large} reads");
    Ok(())
}
