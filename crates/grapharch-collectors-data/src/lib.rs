//! Data Collector Suite: data files, data schemas, tabular sources, APIs and
//! Python declarations.

pub mod api;
pub mod data_file;
pub mod data_schema;
pub mod python;
pub(crate) mod tabular;

pub use tabular::TabularFile;
