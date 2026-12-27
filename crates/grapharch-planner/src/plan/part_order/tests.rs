use {
    super::*,
    grapharch_collectors_rdf::RdfFile,
    grapharch_core::{
        Collector,
        dataset::{Dataset, identity},
        file_identity::testing::graph_writer,
    },
};

/// Two parts of a page of `harbour.ttl`.
const PARTS: &str = r##"@prefix ga: <https://ekgf.org/ontology/grapharch#> .
<urn:harbour:page> ga:sourcePath "harbour.ttl" .
<urn:harbour:copy> ga:partOf <urn:harbour:page> ;
  ga:body "> A copy of the harbour ontology" .
<urn:harbour:member> ga:partOf <urn:harbour:page> ;
  ga:body "\n## Part of the ships ontology\n" .
"##;

fn part(name: &str, order: Option<u32>) -> (Option<u32>, NamedNode) {
    (
        order,
        NamedNode::new_unchecked(format!("urn:harbour:{name}")),
    )
}

async fn view(directory: &tempfile::TempDir) -> Result<RevisionView> {
    let path = directory.path().join("parts.ttl");
    async_fs_io::write_bytes(&path, PARTS.as_ref()).await?;
    let dataset = Dataset::memory()?;
    let (writer, task) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    RdfFile::new("urn:harbour", "urn:parts", path)?
        .collect(&writer)
        .await?;
    drop(writer);
    task.await??;
    let snapshot = dataset.snapshot_for("urn:harbour").await?;
    Ok(RevisionView::new(dataset, snapshot))
}

#[tokio::test]
async fn parts_of_a_made_component_get_an_order_and_an_issue() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let view = view(&directory).await?;
    let component = identity("website-component", &["urn:harbour:page"]);
    for orders in [(Some(0), Some(0)), (None, None), (None, Some(3))] {
        let mut placed = Vec::new();
        for reversed in [false, true] {
            let mut parts =
                vec![part("copy", orders.0), part("member", orders.1)];
            if reversed {
                parts.reverse();
            }
            let order = PartOrder::new(&view, &component, parts);
            let issue =
                order.check().await?.expect("an issue").issue("urn:harbour");
            for expected in
                ["harbour.ttl", "\"A copy of the harbour ontology\""]
            {
                assert!(issue.message.contains(expected), "{issue:?}");
            }
            assert_eq!(issue.code, "undecided-order");
            placed.push(order.into_parts());
        }
        assert_eq!(placed[0], placed[1]);
        assert_eq!(placed[0], [
            part("copy", Some(0)),
            part("member", Some(1))
        ]);
    }
    Ok(())
}

#[tokio::test]
async fn decided_parts_keep_their_orders() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let view = view(&directory).await?;
    let component = identity("website-component", &["urn:harbour:page"]);
    for parts in [vec![part("copy", None)], vec![
        part("member", Some(2)),
        part("copy", Some(7)),
    ]] {
        let order = PartOrder::new(&view, &component, parts.clone());
        assert!(order.check().await?.is_none());
        assert_eq!(order.into_parts(), parts);
    }
    Ok(())
}
