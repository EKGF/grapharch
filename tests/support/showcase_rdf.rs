//! Read the RDF documents a showcase configuration collects.
use {
    anyhow::Result,
    grapharch_core::rdf_codec::{RdfDocument, RdfSyntax},
    oxigraph::{sparql::QueryResults, store::Store},
};

/// Every `ga:rdfDocument` URL of the configured showcase with its media type.
pub async fn documents(configuration: &str) -> Result<Vec<(String, String)>> {
    let store = Store::new()?;
    RdfDocument::new(
        std::fs::read(configuration)?.as_slice(),
        RdfSyntax::Turtle,
        "urn:grapharch:showcase",
    )
    .load(&store)
    .await?;
    let QueryResults::Solutions(rows) =
        oxigraph::sparql::SparqlEvaluator::new()
            .parse_query(
                "PREFIX ga: <https://ekgf.org/ontology/grapharch#> SELECT \
                 ?document ?format WHERE { ?showcase a ga:Showcase ; \
                 ga:rdfDocument ?document . OPTIONAL { ?document ga:format \
                 ?format } } ORDER BY ?document",
            )?
            .on_store(&store)
            .execute()?
    else {
        anyhow::bail!("expected solutions")
    };
    // bounded: at most 64 configured documents.
    let mut documents = Vec::new();
    for row in rows {
        let row = row?;
        let Some(oxrdf::Term::NamedNode(document)) = row.get("document") else {
            anyhow::bail!("documents must be IRIs")
        };
        let format = match row.get("format") {
            Some(oxrdf::Term::Literal(format)) => format.value().to_owned(),
            _ => String::new(),
        };
        documents.push((document.as_str().to_owned(), format));
    }
    Ok(documents)
}
