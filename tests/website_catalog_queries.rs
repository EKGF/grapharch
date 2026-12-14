//! The website catalog reads each selected fragment's metadata in a bounded
//! number of queries.
use {
    anyhow::Result,
    grapharch::app::website,
    grapharch_render_engine::model::Plan,
    grapharch_renderers_website::Catalog,
    std::sync::atomic::Ordering,
};

#[tokio::test]
async fn metadata_queries_do_not_multiply_by_each_fragment_property()
-> Result<()> {
    let source = tempfile::tempdir()?;
    for name in ["index", "guide"] {
        let mut body = format!("# {name}\n\nIntroduction.\n");
        for index in 0..25 {
            body.push_str(&format!(
                "\n## Section {index}\n\nSource-owned section {index}.\n"
            ));
        }
        async_fs_io::write_bytes(
            source.path().join(format!("{name}.md")),
            (body).as_ref(),
        )
        .await?;
    }
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(&definitions, (r#"@prefix ga:<https://ekgf.org/ontology/grapharch#>. <urn:p> a ga:Project;ga:target <urn:t>. <urn:t> a ga:Target;ga:renderer <https://ekgf.org/ontology/grapharch#WebsiteRenderer>;ga:destination "site";ga:scope <urn:s>;ga:profile <urn:f>. <urn:s> a ga:Scope. <urn:f> a ga:Profile."#).as_ref()).await?;
    let built =
        website::collect(source.path(), &definitions, "urn:p", "urn:t", 2)
            .await?;
    let plan = Plan::read(built.dataset.clone(), built.plan).await?;
    let mut entries = plan.entries().await?;
    let mut fragments = 0;
    while entries.next().await?.is_some() {
        fragments += 1;
    }
    let before = built.dataset.select_calls.load(Ordering::Relaxed);
    let catalog = Catalog::read(&plan).await?;
    let calls = built.dataset.select_calls.load(Ordering::Relaxed) - before;
    assert_eq!(catalog.page_count(), 2);
    // Allow two metadata queries per selected fragment plus generous fixed
    // per-page/setup overhead; separate queries for each property exceed this.
    assert!(
        calls <= fragments * 2 + 2 * 20 + 8,
        "Catalog issued {calls} SELECTs for {fragments} fragments"
    );
    assert!(catalog.every_page_has_heading("section-24"));
    Ok(())
}
