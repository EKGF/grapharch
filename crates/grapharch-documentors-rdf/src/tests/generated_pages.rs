//! The pages that list files and models.
use {
    super::fixture::Fixture,
    crate::{AliasPage, ModelIndexes, ModelKind},
    anyhow::Result,
    grapharch_collectors_markdown::GeneratedMarkdownFiles,
    grapharch_core::{dataset::Stage, namespace::term},
    oxrdf::NamedNode,
    std::collections::BTreeSet,
};

/// The routes of the pages in the graph.
fn routes() -> String {
    format!(
        "?page a {} ; {} ?value",
        term("Page"),
        term("route")
    )
}

#[tokio::test]
async fn each_kind_of_model_has_one_index() -> Result<()> {
    let fixture = Fixture::of(&[("a.ttl", ":A a owl:Class .")]).await?;
    let mut indexes = ModelIndexes::default();
    for (kind, file) in [
        (ModelKind::Ontology, "a.ttl"),
        (ModelKind::Ontology, "b.ttl"),
        (ModelKind::Shapes, "s.ttl"),
    ] {
        let page = NamedNode::new(format!("urn:test:{file}"))?;
        let facts =
            indexes.add(&fixture.project, kind, &page, (file, file), 3)?;
        assert_eq!(facts[0].object, kind.section().into());
    }
    indexes
        .write(
            &fixture.writer,
            &fixture.project,
            &GeneratedMarkdownFiles,
        )
        .await?;
    assert_eq!(fixture.values(&routes()).await?, [
        "data/ontologies/",
        "data/shapes/"
    ]);
    Ok(())
}

#[tokio::test]
async fn a_file_that_repeats_subjects_has_a_page() -> Result<()> {
    let fixture = Fixture::of(&[("a.ttl", ":A a owl:Class .")]).await?;
    let mut stream = fixture
        .writer
        .begin_stage(
            fixture.project.as_str(),
            "urn:test:alias",
            "b.ttl",
            "1",
            Stage::Document,
        )
        .await?;
    AliasPage {
        project: &fixture.project,
        path:    "b.ttl",
        title:   "Berths",
        route:   "data/berths/",
        owners:  &BTreeSet::from(["a.ttl".to_owned()]),
        things:  None,
    }
    .write(&mut stream, &GeneratedMarkdownFiles)
    .await?;
    stream.complete().await?;
    assert_eq!(fixture.values(&routes()).await?, ["data/berths/"]);
    Ok(())
}
