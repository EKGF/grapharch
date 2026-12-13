use {
    super::Specifications,
    crate::publication::core::{
        dataset::Dataset,
        namespace::{RDF_TYPE, term},
        site_issue::SiteIssue,
        view::RevisionView,
        writer::GraphWriter,
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
};

const DCT_TITLE: &str = "http://purl.org/dc/terms/title";

/// One published specification with one edition, as triples.
fn specification(
    id: &str,
    slug: &str,
    title: &str,
    route: &str,
) -> Vec<(NamedNode, NamedNode, Term)> {
    let specification = NamedNode::new_unchecked(id);
    let edition = NamedNode::new_unchecked(format!("{id}:edition"));
    vec![
        (
            specification.clone(),
            NamedNode::new_unchecked(RDF_TYPE),
            term("PublishedSpecification").into(),
        ),
        (
            specification.clone(),
            term("slug"),
            Literal::new_simple_literal(slug).into(),
        ),
        (
            specification.clone(),
            NamedNode::new_unchecked(DCT_TITLE),
            Literal::new_simple_literal(title).into(),
        ),
        (
            specification,
            term("specificationEdition"),
            edition.clone().into(),
        ),
        (
            edition.clone(),
            NamedNode::new_unchecked(RDF_TYPE),
            term("SpecificationEdition").into(),
        ),
        (
            edition.clone(),
            NamedNode::new_unchecked(DCT_TITLE),
            Literal::new_simple_literal("Edition").into(),
        ),
        (
            edition,
            term("editionRoute"),
            Literal::new_simple_literal(route).into(),
        ),
    ]
}

/// Two published specifications sharing a slug, and so a Specs route: the
/// first in display order is listed and the other is skipped and reported.
#[tokio::test]
async fn a_shared_slug_keeps_the_first_specification() -> Result<()> {
    let dataset = Dataset::memory()?;
    let (writer, worker) = GraphWriter::spawn(dataset.clone(), 8, 1024 * 1024)?;
    let project = "urn:example:project";
    let mut stream = writer
        .begin(project, "urn:example:definitions", project, "1")
        .await?;
    for (subject, predicate, object) in
        specification("urn:example:b", "harbour", "Beta", "spec/b/")
            .into_iter()
            .chain(specification(
                "urn:example:a",
                "harbour",
                "Alpha",
                "spec/a/",
            ))
    {
        stream
            .write(Quad::new(
                subject,
                predicate,
                object,
                GraphName::DefaultGraph,
            ))
            .await?;
    }
    stream.complete().await?;
    let view = RevisionView::new(
        dataset.clone(),
        dataset.snapshot_for(project).await?,
    );
    let specifications = Specifications::read(&view).await?;
    drop(writer);
    worker.await??;
    assert_eq!(specifications.as_slice().len(), 1);
    assert_eq!(specifications.as_slice()[0].title, "Alpha");
    assert_eq!(specifications.issues(), [
        SiteIssue::DuplicateSpecificationRoute {
            slug:    "harbour".to_owned(),
            kept:    NamedNode::new_unchecked("urn:example:a"),
            dropped: NamedNode::new_unchecked("urn:example:b"),
        }
    ]);
    Ok(())
}
