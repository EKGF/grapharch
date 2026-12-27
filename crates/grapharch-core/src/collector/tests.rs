use {super::*, crate::dataset::Dataset};

const PROJECT: &str = "urn:test:harbour";

/// A source that states one fact, or fails after stating it.
struct Berths {
    source: &'static str,
    fails:  bool,
    role:   SourceRole,
}

#[async_trait]
impl Collector for Berths {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   PROJECT,
            processor: "urn:test:berths",
            source:    self.source,
            describes: Described::Address,
        })
    }

    fn role(&self) -> SourceRole { self.role }

    async fn produce(&self, output: &mut ContributionStream) -> Result<String> {
        output
            .push(vec![oxrdf::Quad::new(
                NamedNode::new(format!("urn:test:{}", self.source))?,
                crate::namespace::term("sourcePath"),
                oxrdf::Literal::new_simple_literal(self.source),
                oxrdf::GraphName::DefaultGraph,
            )])
            .await?;
        ensure!(!self.fails, "the quay is closed");
        Ok("v1".into())
    }
}

async fn collected(role: SourceRole) -> Result<(Dataset, Result<()>)> {
    let dataset = Dataset::memory()?;
    let (writer, task) =
        GraphWriter::spawn(dataset.clone(), 4, 4 * 1024 * 1024)?;
    let work: Vec<Arc<dyn Collector>> = vec![
        Arc::new(Berths { source: "closed", fails: true, role }),
        Arc::new(Berths {
            source: "open",
            fails:  false,
            role:   SourceRole::Content,
        }),
        Arc::new(UnreadableSource::new(
            PROJECT,
            "urn:test:berths",
            "sunk",
            &anyhow::anyhow!("below the water"),
        )),
    ];
    let result = collect_all(work, &writer, 1).await;
    drop(writer);
    task.await??;
    Ok((dataset, result))
}

async fn exported(dataset: &Dataset) -> Result<String> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("graph.nq");
    dataset.export(path.clone()).await?;
    Ok(std::fs::read_to_string(path)?)
}

#[tokio::test]
async fn a_failed_content_source_is_reported_and_costs_only_itself()
-> Result<()> {
    let (dataset, result) = collected(SourceRole::Content).await?;
    result?;
    dataset.ensure_ready(PROJECT).await?;
    let graph = exported(&dataset).await?;
    assert!(graph.contains("urn:test:open"), "{graph}");
    assert!(
        !graph.contains("<urn:test:closed>"),
        "no part of a failed source is documented: {graph}"
    );
    assert!(
        graph.contains("This source is left out: the quay is closed"),
        "{graph}"
    );
    assert!(
        graph.contains("This source is left out: below the water"),
        "{graph}"
    );
    Ok(())
}

#[tokio::test]
async fn a_failed_definition_ends_the_build() -> Result<()> {
    let (_, result) = collected(SourceRole::Definition).await?;
    let error = format!(
        "{:#}",
        result.expect_err("a definition is needed")
    );
    assert!(error.contains("the quay is closed"), "{error}");
    Ok(())
}
