//! Engine-owned shared definitions retained alongside project source
//! contributions.
use {
    super::dataset::{Dataset, MAX_CHUNK_QUADS, Stage},
    anyhow::Result,
    grapharch_rdf_io::rdf::RdfDocument,
    sha2::{Digest, Sha256},
};

fn sources() -> [(&'static str, &'static str); 8] {
    [
        (
            "conformance-languages",
            include_str!("../ontology/conformance-languages.ttl"),
        ),
        (
            "document-types",
            include_str!("../ontology/document-types.ttl"),
        ),
        (
            "renderers",
            include_str!("../ontology/renderers.ttl"),
        ),
        (
            "collectors",
            include_str!("../ontology/collectors.ttl"),
        ),
        (
            "documentors",
            include_str!("../ontology/documentors.ttl"),
        ),
        ("themes", include_str!("../ontology/themes.ttl")),
        (
            "rdf-formats",
            include_str!("../ontology/rdf-formats.ttl"),
        ),
        (
            "chapters",
            include_str!("../ontology/chapters.ttl"),
        ),
    ]
}

/// The IRI of the catalogue `name`, which is also its base IRI.
fn iri(name: &str) -> String {
    format!("https://ekgf.org/ontology/grapharch/catalogue/{name}")
}

pub async fn load(store: &oxigraph::store::Store) -> Result<()> {
    for (name, source) in sources() {
        RdfDocument::turtle(source, &iri(name)).load(store).await?;
    }
    Ok(())
}

const PROCESSOR: &str = "urn:grapharch:processor:definition-catalogue";

/// Retain the shipped definitions beside `project`'s sources. A definition
/// the project already holds at this revision is not written again.
pub async fn retain(dataset: &Dataset, project: &str) -> Result<()> {
    for (name, source) in sources() {
        let catalogue = iri(name);
        let revision = hex::encode(Sha256::digest(source.as_bytes()));
        if dataset
            .is_current(
                Stage::Collect,
                project,
                PROCESSOR,
                &catalogue,
                &revision,
            )
            .await?
        {
            continue;
        }
        let attempt = dataset
            .begin_stage(
                project,
                PROCESSOR,
                &catalogue,
                &revision,
                Stage::Collect,
            )
            .await?;
        let mut statements =
            RdfDocument::turtle(source, &catalogue).reader()?;
        let mut chunk = Vec::new(); // bounded: MAX_CHUNK_QUADS short definitions.
        while let Some(quad) = statements.next_quad().await? {
            chunk.push(quad);
            if chunk.len() == MAX_CHUNK_QUADS {
                attempt.push(std::mem::take(&mut chunk)).await?;
            }
        }
        attempt.push(chunk).await?;
        attempt.complete().await?;
    }
    Ok(())
}
