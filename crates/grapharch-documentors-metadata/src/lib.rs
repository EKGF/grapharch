//! Metadata Documentor Suite: native header metadata and the scope inclusion
//! of configured collector uses.

pub mod native_metadata;
pub mod scope_inclusion;

pub use {
    native_metadata::NativeMetadataDocumentor,
    scope_inclusion::ScopeInclusionDocumentor,
};
