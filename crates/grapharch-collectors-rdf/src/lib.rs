//! RDF Collector Suite: RDF files, RDF URLs and SPARQL endpoints.

pub(crate) mod endpoint;
pub mod http_rdf;
pub(crate) mod logins;
pub(crate) mod rdf_file;
pub mod unavailable;

pub use {
    endpoint::{SparqlEndpointSource, SparqlSourceConfig},
    http_rdf::RdfUrl,
    logins::EndpointLogins,
    rdf_file::RdfFile,
};
