//! Asset Collector Suite: text downloads, generated publication artifacts,
//! and the original bytes of source files.

pub(crate) mod original_file;
pub mod published_artifact;
pub(crate) mod text_asset;

pub use {
    original_file::{OriginalFile, OriginalRoom},
    text_asset::TextAssetFile,
};
