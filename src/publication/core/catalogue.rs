//! Engine-owned shared definitions retained alongside project source
//! contributions.
use {
    super::dataset::{Dataset, Stage},
    anyhow::Result,
    oxrdfio::{RdfFormat, RdfParser},
    sha2::{Digest, Sha256},
};

fn sources() -> [(&'static str, &'static str); 8] {
    [
        (
            "conformance-languages",
            include_str!(
                "../../../docs/other/ontology/conformance-languages.ttl"
            ),
        ),
        (
            "document-types",
            include_str!("../../../docs/other/ontology/document-types.ttl"),
        ),
        (
            "renderers",
            include_str!("../../../docs/other/ontology/renderers.ttl"),
        ),
        (
            "collectors",
            include_str!("../../../docs/other/ontology/collectors.ttl"),
        ),
        (
            "documentors",
            include_str!("../../../docs/other/ontology/documentors.ttl"),
        ),
        (
            "themes",
            include_str!("../../../docs/other/ontology/themes.ttl"),
        ),
        (
            "rdf-formats",
            include_str!("../../../docs/other/ontology/rdf-formats.ttl"),
        ),
        (
            "chapters",
            include_str!("../../../docs/other/ontology/chapters.ttl"),
        ),
    ]
}

pub(crate) fn load(store: &oxigraph::store::Store) -> Result<()> {
    for (_, source) in sources() {
        store.load_from_reader(RdfFormat::Turtle, source.as_bytes())?;
    }
    Ok(())
}

pub(crate) async fn retain(dataset: &Dataset, project: &str) -> Result<()> {
    for (name, source) in sources() {
        let revision = hex::encode(Sha256::digest(source.as_bytes()));
        let attempt = dataset
            .begin_stage(
                project,
                "urn:grapharch:processor:definition-catalogue",
                &format!(
                    "https://ekgf.org/ontology/grapharch/catalogue/{name}"
                ),
                &revision,
                Stage::Collect,
            )
            .await?;
        // bounded: compile-time catalogue contains only the supported engine
        // definitions.
        for quad in RdfParser::from_format(RdfFormat::Turtle)
            .for_slice(source.as_bytes())
        {
            attempt.push(vec![quad?]).await?;
        }
        attempt.complete().await?;
    }
    Ok(())
}
