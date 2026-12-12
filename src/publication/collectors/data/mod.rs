//! Data Collector Suite: data files, data schemas, tabular sources, APIs and
//! Python declarations.

pub(crate) mod api;
pub(crate) mod data_file;
pub(crate) mod data_schema;
pub(crate) mod python;
pub(crate) mod tabular;

pub use tabular::TabularFile;
