//! The link from a contribution to the file that it describes.
use {
    super::*,
    crate::{
        dataset::{Dataset, identity},
        file_identity::{FileScope, testing::graph_writer},
    },
    std::path::Path,
};

const PROJECT: &str = "urn:test:harbour";

/// A source that states nothing and describes `describes`.
struct Notice {
    processor: &'static str,
    describes: Described,
}

#[async_trait]
impl Collector for Notice {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   PROJECT,
            processor: self.processor,
            source:    "notice",
            describes: self.describes.clone(),
        })
    }

    async fn produce(&self, _: &mut ContributionStream) -> Result<String> {
        Ok("v1".into())
    }
}

/// Collect a notice of each processor, in order.
async fn collect(
    writer: &GraphWriter,
    notices: impl IntoIterator<Item = (&'static str, Described)>,
) -> Result<()> {
    for (processor, describes) in notices {
        Notice { processor, describes }.collect(writer).await?;
    }
    Ok(())
}

/// The files that the notice of `processor` is linked to, with their paths.
async fn links(
    dataset: &Dataset,
    processor: &str,
) -> Result<Vec<(String, String)>> {
    let owner = identity("contribution", &[PROJECT, processor, "notice"]);
    let mut rows = dataset
        .select(format!(
            "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT ?file \
             ?path WHERE {{ GRAPH <{}> {{ {owner} ga:describesFile ?file . \
             ?file a ga:SourceFile ; ga:filePath ?path }} }}",
            crate::dataset::CONTROL
        ))
        .await?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await? {
        found.push((row["file"].to_string(), row["path"].to_string()));
    }
    Ok(found)
}

fn local(path: &Path) -> Described { Described::File(path.to_owned().into()) }

#[tokio::test]
async fn collectors_of_one_file_link_to_one_resource() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("berth.ttl");
    std::fs::write(&path, "")?;
    let dataset = Dataset::memory()?;
    let (writer, task) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    collect(&writer, [
        ("urn:test:one", local(&path)),
        ("urn:test:two", local(&path)),
    ])
    .await?;
    let first = links(&dataset, "urn:test:one").await?;
    assert_eq!(first.len(), 1);
    assert_eq!(first, links(&dataset, "urn:test:two").await?);
    drop(writer);
    task.await?
}

#[tokio::test]
async fn the_link_follows_what_the_source_is_now() -> Result<()> {
    let pinned = IdentifiedFile {
        iri:  FileScope::Directory("harbour".into()).file("berth.ttl"),
        path: "berth.ttl".into(),
    };
    let expected = vec![(pinned.iri.to_string(), "\"berth.ttl\"".to_owned())];
    let dataset = Dataset::memory()?;
    // The identifier of a pinned file comes with it.
    let (writer, task) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    let notice = "urn:test:notice";
    collect(&writer, [(notice, Described::Pinned(pinned))]).await?;
    assert_eq!(links(&dataset, notice).await?, expected);
    collect(&writer, [(notice, Described::Restated)]).await?;
    assert_eq!(links(&dataset, notice).await?, expected);
    collect(&writer, [(notice, Described::Address)]).await?;
    assert!(links(&dataset, notice).await?.is_empty());
    drop(writer);
    task.await?
}

#[tokio::test]
async fn a_writer_that_cannot_identify_files_is_an_error() -> Result<()> {
    let dataset = Dataset::memory()?;
    let (writer, task) = GraphWriter::spawn(dataset.clone(), 4, 1024 * 1024)?;
    let error = collect(&writer, [(
        "urn:test:one",
        local(Path::new("berth.ttl")),
    )])
    .await
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("cannot identify files"),
        "{error:#}"
    );
    drop(writer);
    task.await?
}

#[tokio::test]
async fn a_file_that_is_not_there_is_a_source_that_failed() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let dataset = Dataset::memory()?;
    let (writer, task) = graph_writer(dataset.clone(), 4, 1024 * 1024)?;
    let work: Vec<Arc<dyn Collector>> = vec![Arc::new(Notice {
        processor: "urn:test:one",
        describes: local(&directory.path().join("absent.ttl")),
    })];
    collect_all(work, &writer, 1).await?;
    assert!(links(&dataset, "urn:test:one").await?.is_empty());
    dataset.ensure_ready(PROJECT).await?;
    drop(writer);
    task.await?
}

/// A local source that is not there, which the project names.
struct Absent(std::path::PathBuf);

#[async_trait]
impl Collector for Absent {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   PROJECT,
            processor: "urn:test:absent",
            source:    "absent.ttl",
            describes: local(&self.0),
        })
    }

    async fn produce(&self, _: &mut ContributionStream) -> Result<String> {
        Err(
            anyhow::anyhow!("no such file").context(MissingSource {
                source:    "absent.ttl".into(),
                reference: NamedNode::new("urn:test:reference")?,
                file:      Some("project.ttl".into()),
            }),
        )
    }
}

#[tokio::test]
async fn a_missing_source_says_so_before_its_file_cannot_be_identified()
-> Result<()> {
    let directory = tempfile::tempdir()?;
    let dataset = Dataset::memory()?;
    let (writer, task) = graph_writer(dataset, 4, 1024 * 1024)?;
    let work: Vec<Arc<dyn Collector>> =
        vec![Arc::new(Absent(directory.path().join("absent.ttl")))];
    // It is content, but a source that the project names ends the build.
    let error = collect_all(work, &writer, 1).await.unwrap_err();
    assert!(error.downcast_ref::<MissingSource>().is_some());
    let told = format!("{error:#}");
    assert!(
        told.contains("cannot read absent.ttl, which <urn:test:reference>"),
        "{told}"
    );
    assert!(!told.contains("cannot identify"), "{told}");
    drop(writer);
    task.await?
}
