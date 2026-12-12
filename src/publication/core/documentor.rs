//! The documentor contract: every documentor turns collected RDF into
//! documentation fragments.
use {
    crate::publication::core::writer::GraphWriter,
    anyhow::Result,
    async_trait::async_trait,
};

/// A generator of semantic documentation fragments from collected RDF only.
#[async_trait]
pub trait Documentor {
    /// Generate source-linked fragments without deciding publication placement.
    async fn document(&self, writer: &GraphWriter) -> Result<()>;
}
