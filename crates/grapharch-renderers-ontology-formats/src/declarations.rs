//! The declarations of every ontology a site publishes: the reverse mapping
//! types an entity by them when its own document only uses it, as an
//! ontology does with the entities its imports declare.
use {
    super::source::OntologySource,
    anyhow::Result,
    grapharch_core::{
        owl_codec::{Mapped, OwlReadBounds, OwlReader, OwlToRdf},
        rdf_codec::{SourceSyntax, TermBridge},
    },
    owl_rdf_mapping::vocabulary::VocabularyTable,
    std::{num::NonZeroUsize, sync::Arc},
};

/// The declarations observed across the published ontologies. bounded: one
/// entry per declared entity, never one per statement.
#[derive(Default)]
pub struct OntologyDeclarations {
    table: Arc<VocabularyTable>,
}

impl OntologyDeclarations {
    /// No declarations yet.
    pub fn new() -> Self { Self::default() }

    /// Observe the declarations of one ontology, streaming its statements.
    pub async fn observe(&mut self, source: &OntologySource<'_>) -> Result<()> {
        let table = Arc::get_mut(&mut self.table).ok_or_else(|| {
            anyhow::anyhow!(
                "declarations observed while an ontology is published"
            )
        })?;
        match source.syntax {
            SourceSyntax::Rdf(syntax) => {
                let bridge = TermBridge::new(source.base.clone());
                let mut reader = source.quads(syntax)?;
                while let Some(quad) = reader.next_model_quad(&bridge).await? {
                    table.observe(quad.triple());
                }
            },
            SourceSyntax::Owl(syntax) => {
                let bytes = NonZeroUsize::new(source.bytes.len().max(1))
                    .ok_or_else(|| anyhow::anyhow!("empty ontology"))?;
                let mut reader = OwlReader::new(
                    source.bytes,
                    syntax,
                    source.base.as_str(),
                    OwlReadBounds::for_document(bytes),
                )?;
                let mut mapping = OwlToRdf::new(source.base.as_str());
                while let Some(event) = reader.next_event().await? {
                    if let Mapped::Triples(triples) =
                        mapping.event(&event).await?
                    {
                        for triple in &triples {
                            table.observe(triple);
                        }
                    }
                }
            },
        }
        Ok(())
    }

    /// The declarations, shared with a reverse mapping's thread.
    pub(crate) fn table(&self) -> Arc<VocabularyTable> {
        Arc::clone(&self.table)
    }
}
