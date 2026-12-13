//! Completing a contribution again for the same input revision compares it
//! with the active one. The comparison must grow linearly with the
//! contribution, not with its square: large vocabularies repeat this for
//! every collector of every build.
use {
    grapharch::publication::core::dataset::Dataset,
    oxigraph::model::{Literal, NamedNode, Quad},
    std::time::{Duration, Instant},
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

/// Complete `contribution` twice for one revision; the time of the second,
/// compared, completion.
async fn repeat(contribution: &[Quad]) -> anyhow::Result<Duration> {
    let dataset = Dataset::memory()?;
    let mut elapsed = Duration::ZERO;
    for _ in 0..2 {
        let attempt = dataset
            .begin(
                "urn:project:test",
                "urn:collector:a",
                "source",
                "r1",
            )
            .await?;
        for chunk in contribution.chunks(256) {
            attempt.push(chunk.to_vec()).await?;
        }
        let started = Instant::now();
        attempt.complete().await?;
        elapsed = started.elapsed();
    }
    Ok(elapsed)
}

/// The fastest of `SAMPLES` repeated completions of `contribution`. Load on
/// the machine only ever adds time, so the minimum approximates the cost of
/// the work itself.
async fn fastest_repeat(contribution: &[Quad]) -> anyhow::Result<Duration> {
    const SAMPLES: usize = 5;
    let mut fastest = Duration::MAX;
    for _ in 0..SAMPLES {
        fastest = fastest.min(repeat(contribution).await?);
    }
    Ok(fastest)
}

#[tokio::test]
async fn repeat_completion_cost_grows_linearly() -> anyhow::Result<()> {
    let small = fastest_repeat(&quads(1_000, "urn:original-graph")?).await?;
    let large = fastest_repeat(&quads(16_000, "urn:original-graph")?).await?;
    // Sixteen times the content: linear growth costs about sixteen times as
    // much, quadratic growth 256 times. The bound sits between the two with
    // a fourfold margin on either side, so a busy machine cannot fail a
    // linear comparison and a quadratic one cannot pass.
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-4);
    assert!(
        ratio < 64.0,
        "1,000 quads: {small:?}; 16,000 quads: {large:?} ({ratio:.1}x)"
    );
    Ok(())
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
