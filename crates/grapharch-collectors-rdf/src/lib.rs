//! RDF Collector Suite: RDF files, RDF URLs and SPARQL endpoints.

pub(crate) mod endpoint;
pub mod http_rdf;
pub(crate) mod rdf_file;
pub mod unavailable;

pub use {
    endpoint::{SparqlEndpointSource, SparqlSourceConfig},
    http_rdf::RdfUrl,
    rdf_file::RdfFile,
};
