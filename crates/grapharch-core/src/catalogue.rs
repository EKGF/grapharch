//! Engine-owned shared definitions retained alongside project source
//! contributions.
use {
    super::dataset::{Dataset, Stage},
    crate::rdf_codec::RdfDocument,
    anyhow::Result,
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

pub async fn retain(dataset: &Dataset, project: &str) -> Result<()> {
    for (name, source) in sources() {
        let catalogue = iri(name);
        let revision = hex::encode(Sha256::digest(source.as_bytes()));
        let attempt = dataset
            .begin_stage(
                project,
                "urn:grapharch:processor:definition-catalogue",
                &catalogue,
                &revision,
                Stage::Collect,
            )
            .await?;
        let mut statements =
            RdfDocument::turtle(source, &catalogue).reader()?;
        while let Some(quad) = statements.next_quad().await? {
            attempt.push(vec![quad]).await?;
        }
        attempt.complete().await?;
    }
    Ok(())
}
