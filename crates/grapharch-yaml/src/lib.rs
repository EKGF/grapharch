//! The one YAML reader and writer of GraphArch: front matter, configuration,
//! manifests and data files all pass through here.
//!
//! The parser is `serde-saphyr`, written in safe Rust. Its options are
//! fixed in [`reader`] so every source reads by the same YAML 1.2 core
//! schema rules: only `true` and `false` are booleans, `<<` is an ordinary
//! key, a repeated key is an error and one input holds one document.
//!
//! [`Value`] is the tree of a document whose shape the source decides, such
//! as an MkDocs configuration or an OpenAPI contract.
mod mapping;
mod number;
mod reader;
mod tags;
mod value;
mod writer;

pub use {
    mapping::Mapping,
    number::Number,
    reader::{Error, from_slice, from_str},
    tags::first_local_tag,
    value::Value,
    writer::{SerializeError, to_string},
};

#[cfg(test)]
mod tests;
