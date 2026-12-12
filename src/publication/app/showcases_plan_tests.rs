//! Renderer plan behaviour over the specification showcase, which the
//! application assembles from collected sources.
use {crate::publication::renderers::engine::model::Plan, anyhow::Result};

#[tokio::test]
async fn repeated_internal_links_do_not_repeat_graph_queries() -> Result<()> {
    let (dataset, plans) = super::specification(std::path::Path::new(
        "examples/specification/project.ttl",
    ))
    .await?;
    let plan = Plan::read(dataset.clone(), plans[0].clone()).await?;
    let before = dataset
        .select_calls
        .load(std::sync::atomic::Ordering::Relaxed);
    let mut previous = None;
    for _ in 0..100 {
        let link = plan.link("urn:specification:subject", "section").await?;
        assert!(link.starts_with('#'));
        if let Some(previous) = &previous {
            assert_eq!(previous, &link);
        }
        previous = Some(link);
    }
    assert_eq!(
        dataset
            .select_calls
            .load(std::sync::atomic::Ordering::Relaxed),
        before,
        "links to pinned plan subjects must use the bounded index rather than \
         re-querying the whole plan"
    );
    Ok(())
}
