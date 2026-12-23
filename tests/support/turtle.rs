//! Turtle fixtures read through GraphArch's own RDF codecs. Each document
//! has its own base IRI, so blank nodes of different documents stay apart.
use {
    anyhow::Result,
    grapharch_core::rdf_codec::{RdfDocument, RdfSyntax},
    oxigraph::store::Store,
    oxrdf::Quad,
};

fn base() -> String { format!("urn:uuid:{}", uuid::Uuid::new_v4()) }

/// Add every statement of `turtle` to `store`.
pub async fn load(store: &Store, turtle: impl AsRef<[u8]>) -> Result<()> {
    Ok(
        RdfDocument::new(turtle.as_ref(), RdfSyntax::Turtle, &base())
            .load(store)
            .await?,
    )
}

/// Every statement of `turtle`, in document order.
pub async fn quads(turtle: impl AsRef<[u8]>) -> Result<Vec<Quad>> {
    Ok(
        RdfDocument::new(turtle.as_ref(), RdfSyntax::Turtle, &base())
            .quads()
            .await?,
    )
}
