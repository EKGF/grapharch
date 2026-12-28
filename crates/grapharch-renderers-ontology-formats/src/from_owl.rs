//! Serializations of an OWL original: the other OWL 2 syntaxes by
//! re-encoding its events, and every RDF syntax through the forward mapping
//! of `owl-rdf-mapping`, one event at a time.
use {
    super::{DownloadFormat, Downloads, SkipReason, source::OntologySource},
    anyhow::Result,
    grapharch_rdf_io::{
        owl::{
            DeclaredProperties,
            Mapped,
            OwlReadBounds,
            OwlReader,
            OwlToRdf,
            Unmapped,
        },
        rdf::SourceSyntax,
    },
    rdf_structural_model::{self as model, BlankNodeId},
    std::{num::NonZeroUsize, path::Path},
};

impl OntologySource<'_> {
    pub(crate) async fn publish_owl(
        &self,
        directory: &Path,
        formats: Vec<DownloadFormat>,
        downloads: &mut Downloads,
    ) -> Result<()> {
        let SourceSyntax::Owl(syntax) = self.syntax else {
            anyhow::bail!("an RDF original is not read as OWL")
        };
        // An OWL document holds one graph: N-Quads adds nothing to N-Triples.
        let mut outputs = self
            .outputs(
                directory,
                formats
                    .into_iter()
                    .filter(|format| *format != DownloadFormat::NQuads)
                    .collect(),
            )
            .await?;
        let bytes = NonZeroUsize::new(self.bytes.len().max(1))
            .ok_or_else(|| anyhow::anyhow!("empty ontology"))?;
        let bounds = OwlReadBounds::for_document(bytes);
        let declared =
            DeclaredProperties::read(self.bytes, syntax, bounds).await?;
        let mut reader = OwlReader::new(
            self.bytes,
            syntax,
            self.base.as_str(),
            bounds,
            declared,
        )?;
        let mut mapping = OwlToRdf::new(self.base.as_str());
        let mut unmapped = 0u64;
        let mut first = None;
        while let Some(event) = reader.next_event().await? {
            for output in &mut outputs {
                output.event(&event).await;
            }
            match mapping.event(&event).await? {
                Mapped::Triples(triples) => {
                    for triple in triples {
                        let quad = model::Quad::new(
                            self.relabelled(triple, |node| self.merged(node))?,
                            model::GraphName::Default,
                        );
                        for output in &mut outputs {
                            output.quad(&quad).await;
                        }
                    }
                },
                Mapped::Unmapped(construct) => {
                    unmapped += 1;
                    first.get_or_insert_with(|| {
                        match construct {
                            Unmapped::Axiom { kind, reason } => {
                                format!("{kind}: {reason}")
                            },
                            Unmapped::Header { reason } => reason,
                        }
                    });
                },
            }
        }
        if let Some(first) = first {
            for output in &mut outputs {
                if matches!(output.syntax(), SourceSyntax::Rdf(_)) {
                    output.abandon(SkipReason::NotRdfMappable {
                        unmapped,
                        first: first.clone(),
                    });
                }
            }
        }
        for output in outputs {
            output.finish(downloads).await?;
        }
        Ok(())
    }

    /// The mapping scopes each event's blank nodes apart; a document's
    /// writers take one scope, so each label carries its event's scope.
    fn merged(&self, node: BlankNodeId) -> Result<BlankNodeId> {
        let scope = node.scope().as_str();
        if scope == self.base.as_str() {
            return Ok(node);
        }
        let event = scope
            .strip_prefix(self.base.as_str())
            .and_then(|rest| rest.strip_prefix(OwlToRdf::SCOPE_FRAGMENT))
            .ok_or_else(|| {
                anyhow::anyhow!("blank node from a foreign scope {scope}")
            })?;
        self.blank(format!("e{event}x{}", node.label()))
    }
}
