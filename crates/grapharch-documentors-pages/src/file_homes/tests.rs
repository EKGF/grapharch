use {
    super::*,
    async_trait::async_trait,
    grapharch_core::{
        dataset::{Dataset, identity},
        file_identity::{FileIdentifier, FileScope, IdentifiedFile},
    },
    std::{path::Path, sync::Arc},
};

/// The sources are the directory `docs` of their repository.
struct Harbour;

#[async_trait]
impl FileIdentifier for Harbour {
    async fn identify(&self, file: &Path) -> Result<IdentifiedFile> {
        let path = file.to_str().unwrap().to_owned();
        let iri = FileScope::Directory("harbour".into()).file(&path);
        Ok(IdentifiedFile { iri, path })
    }
}

#[test]
fn placement_follows_content_precedence() {
    let ontologies = term("OntologiesSection");
    assert_eq!(
        Placement::decide(true, Some(ontologies.clone()), true),
        Placement::HomePage
    );
    assert_eq!(
        Placement::decide(false, Some(ontologies.clone()), true),
        Placement::Model(ontologies.clone())
    );
    assert_eq!(
        Placement::decide(false, None, true),
        Placement::Schema
    );
    assert_eq!(
        Placement::decide(false, None, false),
        Placement::Dataset
    );
    assert_eq!(Placement::HomePage.section(), None);
    assert_eq!(Placement::Dataset.chapter(), term("DataChapter"));
}

#[tokio::test]
async fn only_a_file_with_a_home_page_is_placed() -> Result<()> {
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 4, 1 << 20)?;
    let project = NamedNode::new("https://example.org/harbour")?;
    let page = identity("page", &["berth"]);
    let mut homes = FileHomes::default();
    homes.place("berth.csv", Placement::Dataset, page.clone())?;
    let files = BTreeMap::from([(
        "berth.csv".to_owned(),
        SourceFile::from("docs/berth.csv"),
    )]);
    // No writer makes up the identifier of a file.
    assert!(homes.write(&writer, &project, &files, "r1").await.is_err());
    let writer = writer.identifying(Arc::new(Harbour));
    homes.write(&writer, &project, &files, "r1").await?;
    // Another collector describes a file that no page documents.
    let mut stream = writer
        .begin(project.as_str(), "urn:other", "other", "r1")
        .await?;
    let other = NamedNode::from(writer.file(&"LICENSE".into()).await?.iri);
    for (property, value) in [
        (
            NamedNode::new_unchecked(RDF_TYPE),
            Term::from(term("SourceFile")),
        ),
        (
            term("filePath"),
            Literal::new_simple_literal("LICENSE").into(),
        ),
        (
            term("sourcePath"),
            Literal::new_simple_literal("LICENSE").into(),
        ),
    ] {
        stream
            .write(Quad::new(
                other.clone(),
                property,
                value,
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    stream.complete().await?;
    drop(writer);
    worker.await??;
    let snapshot = dataset.snapshot_for(project.as_str()).await?;
    let view = RevisionView::new(dataset, snapshot);
    let read = FileHomes::read(&view).await?;
    assert_eq!(read.homes.len(), 1);
    // Readers know a file by its path in the website.
    assert_eq!(read.get("berth.csv").unwrap().page, page);
    let file = FileScope::Directory("harbour".into()).file("docs/berth.csv");
    assert_eq!(
        view.text(&file.into(), "filePath").await?,
        "docs/berth.csv"
    );
    Ok(())
}
