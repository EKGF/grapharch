//! Data files as DCAT distributions: format, size and a bounded schema
//! preview, read without loading a whole file.
mod collector;
mod format;
mod kind;
mod preview;
#[cfg(test)]
mod tests;

pub use {collector::DataFile, format::DataFormat};
