//! Serializations of an RDF original: every RDF syntax by re-encoding its
//! statements, and the OWL 2 syntaxes through the whole-document reverse
//! mapping of `owl-rdf-mapping`.
use {
    super::{
        DownloadFormat,
        Downloads,
        OntologyDeclarations,
        SkipReason,
        annotation_use::AnnotationUse,
        output::Output,
        reverse::Reversed,
        source::OntologySource,
        typing::{Refusals, Typing},
    },
    anyhow::Result,
    grapharch_rdf_io::{
        owl::OwlEvent,
        rdf::{QuadReader, RdfSyntax, ReadBounds, SourceSyntax},
    },
    iri_rfc3987::Iri,
    owl_rdf_mapping::{
        CancellationToken,
        Limits,
        MappingError,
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
        // One survey pass: whether the source holds named graphs, how it
        // uses the annotation properties, and the index the reverse mapping
        // reads. bounded: the statements of one
        // collected source, capped at its byte limit.
        let mut index = MemoryQuadIndexWriter::new(GraphScope::Union);
        let mut named = false;
        let mut used = AnnotationUse::new(declarations);
        let mut reader = self.quads(syntax)?;
        while let Some(quad) = reader.next_model_quad().await? {
            named |= !matches!(quad.graph(), GraphName::Default);
            used.observe(quad.triple());
            index.push(self.writable(quad)?)?;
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
        while let Some(quad) = reader.next_model_quad().await? {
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
            let mut added = used.undeclared();
            let typing = Typing::new(declarations, &added);
            let mut reader = GraphDocumentReader::new(
                &graph,
                &typing,
                &limits,
                &cancellation,
            );
            let mut refusals = Refusals::default();
            // The header comes first, and the declarations before the
            // axioms that use them.
            let mut headed = false;
            let mut declared = false;
            loop {
                let outcome = match Box::pin(reader.next()).await {
                    Ok(Some(entry)) => {
                        let (_, entry) = entry.into_parts();
                        match entry.into_parts().1 {
                            Ok(item) => Reversed::Event(Reversed::event(item)),
                            Err(error) => Reversed::Refused(error),
                        }
                    },
                    Ok(None) => break,
                    // The document reader cannot continue past a refused
                    // ontology header.
                    Err(ReadError::Mapping(error)) => {
                        refusals.add(error, &used);
                        break;
                    },
                    Err(error) => anyhow::bail!(error.to_string()),
                };
                match outcome {
                    Reversed::Event(event) => {
                        headed |= matches!(event, OwlEvent::Ontology(_));
                        if !headed {
                            continue;
                        }
                        if !declared && matches!(event, OwlEvent::Axiom(_)) {
                            declared = true;
                            Self::declare(&added, &mut outputs).await;
                        }
                        for output in &mut outputs {
                            output.event(&event).await;
                        }
                    },
                    Reversed::Refused(reason) => {
                        refusals.add(reason, &used);
                    },
                }
            }
            if !headed && refusals.is_empty() {
                refusals.add(MappingError::MissingOntologyHeader, &used);
            }
            if headed && !declared {
                Self::declare(&added, &mut outputs).await;
            }
            if !refusals.is_empty() {
                for output in &mut outputs {
                    output.refuse(SkipReason::NotOwlMappable(refusals.clone()));
                }
            }
            downloads.guessed = added
                .iter()
                .filter(|property| !declarations.is_known_annotation(property))
                .cloned()
                .collect();
            downloads.declared.append(&mut added);
        }
        for output in outputs {
            output.finish(downloads).await?;
        }
        Ok(())
    }

    /// Declare the annotation properties the original only uses.
    async fn declare(properties: &[Iri<String>], outputs: &mut [Output]) {
        for property in properties {
            let event = OwlEvent::annotation_property(property.clone());
            for output in &mut *outputs {
                output.event(&event).await;
            }
        }
    }
}
