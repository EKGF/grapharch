//! Bounded schema previews, one reader per format family.
mod delimited;
mod json;
mod model;
mod parquet;
mod rdf;
mod thrift;

pub(super) use {
    delimited::header as delimited_header,
    json::keys as json_keys,
    model::{Field, Preview, TermCounts},
    parquet::schema as parquet_schema,
    rdf::count as rdf_terms,
};
