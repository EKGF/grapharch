//! What kind of model a file declares.
use {
    super::fixture::{Fixture, harbour},
    crate::{ModelKind, SubjectBound},
    anyhow::Result,
    oxrdf::NamedNode,
};

async fn kind(turtle: &str) -> Result<Option<(ModelKind, Option<NamedNode>)>> {
    let fixture = Fixture::of(&[("model.ttl", turtle)]).await?;
    let sources = fixture.sources(true, SubjectBound::default()).await?;
    ModelKind::of(&sources.sources[0].view).await
}

#[tokio::test]
async fn an_ontology_names_its_page() -> Result<()> {
    assert_eq!(
        kind(":o a owl:Ontology . :Berth a owl:Class .").await?,
        Some((ModelKind::Ontology, Some(harbour("o"))))
    );
    Ok(())
}

#[tokio::test]
async fn a_vocabulary_without_an_ontology_has_no_name() -> Result<()> {
    assert_eq!(
        kind(":Berth a rdfs:Class .").await?,
        Some((ModelKind::Ontology, None))
    );
    Ok(())
}

#[tokio::test]
async fn an_ontology_with_more_shapes_than_terms_is_a_shape_set() -> Result<()>
{
    let turtle = ":o a owl:Ontology . :Berth a owl:Class . :A a sh:NodeShape \
                  . :B a sh:NodeShape .";
    assert_eq!(
        kind(turtle).await?,
        Some((ModelKind::Shapes, Some(harbour("o"))))
    );
    Ok(())
}

#[tokio::test]
async fn as_many_shapes_as_terms_leave_it_an_ontology() -> Result<()> {
    let turtle = ":o a owl:Ontology . :Berth a owl:Class . :A a sh:NodeShape .";
    assert_eq!(
        kind(turtle).await?,
        Some((ModelKind::Ontology, Some(harbour("o"))))
    );
    Ok(())
}

#[tokio::test]
async fn a_concept_scheme_is_a_taxonomy_and_data_is_no_model() -> Result<()> {
    assert_eq!(
        kind(":Statuses a skos:ConceptScheme .").await?,
        Some((ModelKind::Taxonomy, Some(harbour("Statuses"))))
    );
    assert_eq!(kind(":berth1 a :Berth .").await?, None);
    Ok(())
}
