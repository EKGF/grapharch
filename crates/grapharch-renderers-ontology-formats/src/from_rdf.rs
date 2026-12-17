//! Serializations of an RDF original: every RDF syntax by re-encoding its
//! statements, and the OWL 2 syntaxes through the whole-document reverse
//! mapping of `owl-rdf-mapping`.
use {
    super::{
        DownloadFormat,
        Downloads,
        OntologyDeclarations,
        SkipReason,
        reverse::Reversed,
        source::OntologySource,
    },
    anyhow::Result,
    grapharch_core::rdf_codec::{
        QuadReader,
        RdfSyntax,
        ReadBounds,
        SourceSyntax,
        TermBridge,
    },
    owl_rdf_mapping::{
        CancellationToken,
        Limits,
        ReadError,
        index::{
            GraphDocumentReader,
            GraphScope,
            IndexedGraph,
            MemoryQuadIndexWriter,
        },
    },
    rdf_structural_model::GraphName,
    std::{num::NonZeroUsize, path::Path},
};

impl OntologySource<'_> {
    pub(crate) fn quads(&self, syntax: RdfSyntax) -> Result<QuadReader<&[u8]>> {
        let bytes = NonZeroUsize::new(self.bytes.len().max(1))
            .ok_or_else(|| anyhow::anyhow!("empty ontology"))?;
        Ok(QuadReader::new(
            self.bytes,
            syntax,
            self.base.as_str(),
            ReadBounds::for_document(bytes),
        )?)
    }

    pub(crate) async fn publish_rdf(
        &self,
        directory: &Path,
        formats: Vec<DownloadFormat>,
        declarations: &OntologyDeclarations,
        downloads: &mut Downloads,
    ) -> Result<()> {
        let SourceSyntax::Rdf(syntax) = self.syntax else {
            anyhow::bail!("an OWL original is not read as RDF")
        };
        let bridge = TermBridge::new(self.base.clone());
        // One survey pass: whether the source holds named graphs, and the
        // index the reverse mapping reads. bounded: the statements of one
        // collected source, capped at its byte limit.
        let mut index = MemoryQuadIndexWriter::new(GraphScope::Union);
        let mut named = false;
        let mut reader = self.quads(syntax)?;
        while let Some(quad) = reader.next_model_quad(&bridge).await? {
            named |= !matches!(quad.graph(), GraphName::Default);
            index.push(quad)?;
        }
        // N-Quads only adds to the other formats for a dataset.
        let (rdf, owl): (Vec<_>, Vec<_>) = formats
            .into_iter()
            .filter(|format| *format != DownloadFormat::NQuads || named)
            .partition(|format| {
                matches!(format.syntax(), SourceSyntax::Rdf(_))
            });
        let mut outputs = self.outputs(directory, rdf).await?;
        if named {
            for output in &mut outputs {
                output.abandon_unless_datasets(SkipReason::NamedGraphs);
            }
        }
        let mut reader = self.quads(syntax)?;
        while let Some(quad) = reader.next_model_quad(&bridge).await? {
            for output in &mut outputs {
                output.quad(&quad).await;
            }
        }
        for output in outputs {
            output.finish(downloads).await?;
        }
        let mut outputs = self.outputs(directory, owl).await?;
        if named {
            for output in &mut outputs {
                output.abandon(SkipReason::NamedGraphs);
            }
        } else {
            let index = index.finish()?;
            let graph = IndexedGraph::new(&index, GraphName::Default);
            let (limits, cancellation) =
                (Limits::default(), CancellationToken::default());
            let table = declarations.table();
            let mut reader = GraphDocumentReader::new(
                &graph,
                table.as_ref(),
                &limits,
                &cancellation,
            );
            let mut refused = 0u64;
            let mut first = None;
            loop {
                let outcome = match Box::pin(reader.next()).await {
                    Ok(Some(entry)) => {
                        let (_, entry) = entry.into_parts();
                        match entry.into_parts().1 {
                            Ok(item) => Reversed::Event(Reversed::event(item)),
                            Err(error) => Reversed::Refused(error.to_string()),
                        }
                    },
                    Ok(None) => break,
                    // The document reader cannot continue past a refused
                    // ontology header.
                    Err(ReadError::Mapping(error)) => {
                        refused += 1;
                        first.get_or_insert(error.to_string());
                        break;
                    },
                    Err(error) => anyhow::bail!(error.to_string()),
                };
                match outcome {
                    Reversed::Event(event) => {
                        for output in &mut outputs {
                            output.event(&event).await;
                        }
                    },
                    Reversed::Refused(reason) => {
                        refused += 1;
                        first.get_or_insert(reason);
                    },
                }
            }
            if let Some(first) = first {
                for output in &mut outputs {
                    output.abandon(SkipReason::NotOwlMappable {
                        refused,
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
}
