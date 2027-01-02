//! Which terms the project only uses.
use {
    super::fixture::{Fixture, harbour},
    crate::ForeignTerms,
    anyhow::Result,
    oxrdf::NamedNode,
};

#[tokio::test]
async fn known_and_imported_vocabularies_are_foreign() -> Result<()> {
    let fixture = Fixture::of(&[(
        "o.ttl",
        "<https://example.org/harbour> a owl:Ontology ; \
         owl:imports <https://example.org/ships#> . :Berth a owl:Class .",
    )])
    .await?;
    let foreign =
        ForeignTerms::read(&fixture.dataset, &fixture.view().await?).await?;
    for iri in [
        "http://www.w3.org/2004/02/skos/core#Concept",
        "https://example.org/ships#Ship",
        "urn:uuid:0193f0a6-0000-7000-8000-000000000000",
        "URN:UUID:0193f0a6-0000-7000-8000-000000000000",
    ] {
        assert!(foreign.contains(&NamedNode::new(iri)?), "{iri}");
    }
    assert!(!foreign.contains(&harbour("Berth")));
    Ok(())
}
