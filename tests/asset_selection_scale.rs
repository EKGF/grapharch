use {
    anyhow::Result,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        collect_all,
        dataset::Dataset,
        writer::GraphWriter,
    },
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
    std::{collections::BTreeSet, sync::Arc},
};

#[tokio::test]
async fn asset_selection_ignores_unrelated_rdf_contribution_products()
-> Result<()> {
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(
        &definitions,
        (format!(
            r#"{}
ex:scope ga:include ex:explicit-asset .
ex:subject ga:asset ex:direct-asset .
ex:intro-body ga:asset ex:attached-asset .
ex:model-body ga:derivedFrom ex:source-owner .
ex:source-owner ga:asset ex:inherited-asset .

ex:target ga:productLogo ex:logo-asset .
ex:unselected-fragment ga:subject ex:unselected ; ga:asset ex:hidden-asset .
ex:explicit-asset a ga:BinaryAsset ; ga:format "image/png" .
ex:direct-asset a ga:BinaryAsset ; ga:format "image/png" .
ex:attached-asset a ga:BinaryAsset ; ga:format "image/png" .
ex:inherited-asset a ga:BinaryAsset ; ga:format "image/png" .
ex:logo-asset a ga:BinaryAsset ; ga:format "image/png" .
ex:hidden-asset a ga:BinaryAsset ; ga:format "image/png" .
"#,
            include_str!("../examples/specification/project.ttl")
        ))
        .as_ref(),
    )
    .await?;
    let mut configured = tokio::fs::read_to_string(&definitions).await?;
    for subject in 0..16 {
        configured.push_str(&format!(
            "ex:scope ga:include <urn:dependency:subject:{subject}> .\n"
        ));
    }
    async_fs_io::write_bytes(&definitions, (configured).as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
    let mut work: Vec<Arc<dyn Collector>> = vec![Arc::new(RdfFile::new(
        "urn:specification:project",
        "urn:asset-scale:definitions",
        definitions,
    )?)];
    // bounded: 32 unrelated source contributions, 16 native descriptions each.
    // The graph-membership join shape, rather than corpus bytes, caused the
    // bug.
    for contribution in 0..32 {
        let path = source.path().join(format!("dependency-{contribution}.ttl"));
        let mut data = String::new();
        for resource in 0..16 {
            data.push_str(&format!(
                "<urn:dependency:{contribution}:{resource}> \
                 <urn:dependency:predicate> \
                 <urn:dependency:object:{resource}> .\n"
            ));
        }
        async_fs_io::write_bytes(&path, (data).as_ref()).await?;
        work.push(Arc::new(RdfFile::new(
            "urn:specification:project",
            &format!("urn:asset-scale:collector:{contribution}"),
            path,
        )?));
    }
    collect_all(work, &writer, 8).await?;
    let revision = Assembler::new(dataset.clone())
        .assemble("urn:specification:project")
        .await?;
    let plan = TargetPlanner::new(dataset.clone(), revision)
        .resolve(
            "urn:specification:project",
            &NamedNode::new("urn:specification:target")?,
            &writer,
        )
        .await?;
    let pattern = Dataset::logical_pattern(
        &plan.snapshot,
        &format!(
            "{} <https://ekgf.org/ontology/grapharch#asset> ?asset",
            plan.id
        ),
        0,
    );
    let mut rows = dataset
        .select(format!(
            "SELECT DISTINCT ?asset WHERE {{ {pattern} }}"
        ))
        .await?;
    // bounded: six fixture assets, five of which should be selected.
    let mut assets = BTreeSet::new();
    while let Some(row) = rows.next().await? {
        assets.insert(row["asset"].to_string());
    }
    let expected = ["explicit", "direct", "attached", "inherited", "logo"]
        .into_iter()
        .map(|kind| format!("<urn:specification:{kind}-asset>"))
        .collect();
    assert_eq!(
        assets, expected,
        "all existing asset attachment paths must remain selected, with \
         unselected subjects excluded"
    );
    drop(writer);
    worker.await??;
    Ok(())
}

/// The solutions that planning a target without assets produces, beside
/// `contributions` RDF files that each describe an asset of no selected
/// subject.
async fn empty_selection_work(contributions: usize) -> Result<u64> {
    let source = tempfile::tempdir()?;
    let definitions = source.path().join("project.ttl");
    async_fs_io::write_bytes(
        &definitions,
        (include_str!("../examples/specification/project.ttl")).as_ref(),
    )
    .await?;
    let dataset = Dataset::memory()?;
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
    let mut work: Vec<Arc<dyn Collector>> = vec![Arc::new(RdfFile::new(
        "urn:specification:project",
        "urn:empty-assets:definitions",
        definitions,
    )?)];
    for contribution in 0..contributions {
        let path = source.path().join(format!("dependency-{contribution}.ttl"));
        async_fs_io::write_bytes(&path, (format!("<urn:property:{contribution}> <http://www.w3.org/2000/01/rdf-schema#range> <https://ekgf.org/ontology/grapharch#BinaryAsset> .\n<urn:unselected:{contribution}> a <https://ekgf.org/ontology/grapharch#BinaryAsset> ; <https://ekgf.org/ontology/grapharch#format> \"image/png\" .\n")).as_ref()).await?;
        work.push(Arc::new(RdfFile::new(
            "urn:specification:project",
            &format!("urn:empty-assets:collector:{contribution}"),
            path,
        )?));
    }
    collect_all(work, &writer, 8).await?;
    let revision = Assembler::new(dataset.clone())
        .assemble("urn:specification:project")
        .await?;
    dataset.record_queries();
    let plan = TargetPlanner::new(dataset.clone(), revision)
        .resolve(
            "urn:specification:project",
            &NamedNode::new("urn:specification:target")?,
            &writer,
        )
        .await?;
    let work = dataset.recorded_work()?;
    let pattern = Dataset::logical_pattern(
        &plan.snapshot,
        &format!(
            "{} <https://ekgf.org/ontology/grapharch#asset> ?asset",
            plan.id
        ),
        0,
    );
    let mut rows = dataset
        .select(format!("SELECT ?asset WHERE {{ {pattern} }}"))
        .await?;
    assert!(rows.next().await?.is_none());
    drop(writer);
    worker.await??;
    Ok(work)
}

/// The prior selector joined every source head with every other: it took over
/// two minutes for the 355 contributions of a real documentation build.
#[tokio::test]
async fn empty_asset_selection_does_not_expand_native_dependency_graphs()
-> Result<()> {
    let small = empty_selection_work(32).await?;
    let large = empty_selection_work(128).await?;
    assert!(small > 0, "no query was recorded");
    // Four times the contributions; the join cost sixteen times as much.
    assert!(large <= small * 5, "{small} -> {large} solutions");
    Ok(())
}
