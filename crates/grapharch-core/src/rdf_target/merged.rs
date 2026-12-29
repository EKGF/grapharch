//! The merged statements of an RDF target's sources, in deterministic order,
//! serialized once per declared format.
use {
    super::{format::Serialization, source_text::SourceText},
    anyhow::{Result, ensure},
    grapharch_rdf_io::rdf::{DatasetWriter, Prefixes},
    oxrdf::Quad,
    std::collections::HashSet,
    tokio::io::AsyncWrite,
};

pub(super) struct MergedSources {
    quads:    Vec<Quad>, // bounded: source_text::MAX_QUADS.
    prefixes: Prefixes,
}

impl MergedSources {
    /// Parse every source into one graph of distinct statements.
    pub(super) async fn parse(sources: &[SourceText]) -> Result<Self> {
        let mut quads = HashSet::new();
        let mut prefixes = Prefixes::default();
        for source in sources {
            source.parse(&mut quads, &mut prefixes).await?;
        }
        // Deterministic output: statements in lexical order.
        let mut quads = quads.into_iter().collect::<Vec<_>>();
        quads.sort_by_cached_key(ToString::to_string);
        Ok(Self { quads, prefixes })
    }

    /// Write the merged statements to `sink` in one declared format,
    /// returning the flushed sink.
    pub(super) async fn serialize<W: AsyncWrite + Unpin>(
        &self,
        serialization: &Serialization,
        sink: W,
    ) -> Result<W> {
        ensure!(
            serialization.holds_datasets() ||
                self.quads
                    .iter()
                    .all(|quad| quad.graph_name.is_default_graph()),
            "{} ({}) cannot represent the named graphs of the merged sources",
            serialization.iri,
            serialization.media_type
        );
        let mut writer =
            DatasetWriter::new(sink, serialization.syntax, &self.prefixes)
                .await?;
        for quad in &self.quads {
            writer.write(quad).await?;
        }
        Ok(writer.finish().await?)
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::rdf_target::names::{FileExtension, MediaType},
        grapharch_rdf_io::rdf::{RdfDocument, RdfSyntax},
        oxrdf::NamedNode,
    };

    fn serialization(media_type: &str) -> Result<Serialization> {
        Ok(Serialization {
            iri:        NamedNode::new("urn:example:format")?,
            media_type: MediaType::try_new(media_type)?,
            extension:  FileExtension::try_new("x")?,
            syntax:     RdfSyntax::from_media_type(media_type).unwrap(),
        })
    }

    #[tokio::test]
    async fn only_dataset_formats_publish_named_graphs() -> Result<()> {
        let source = SourceText::new(
            "<urn:s> <urn:p> <urn:o> <urn:g> .\n<urn:s> <urn:p> <urn:o> .\n"
                .into(),
            "application/n-quads",
            "https://example.org/",
        )?;
        let merged = MergedSources::parse(&[source]).await?;
        for media_type in [
            "text/turtle",
            "application/n-triples",
            "application/rdf+xml",
        ] {
            let error = merged
                .serialize(&serialization(media_type)?, Vec::new())
                .await
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("cannot represent the named graphs"),
                "{error}"
            );
        }
        for media_type in [
            "application/n-quads",
            "application/trig",
            "application/ld+json",
        ] {
            let serialization = serialization(media_type)?;
            let bytes = merged.serialize(&serialization, Vec::new()).await?;
            let parsed = RdfDocument::new(
                &bytes,
                serialization.syntax,
                "https://example.org/",
            )
            .quads()
            .await?;
            assert_eq!(parsed.len(), 2, "{media_type}");
        }
        Ok(())
    }
    #[tokio::test]
    async fn a_declared_n3_format_declares_its_prefixes_as_n3_does()
    -> Result<()> {
        let source = SourceText::new(
            "@prefix ex: <https://example.org/> . ex:s ex:p ex:o, \"é\"@en, [ \
             ex:p 5 ] ."
                .into(),
            "text/turtle",
            "https://example.org/",
        )?;
        let merged = MergedSources::parse(&[source]).await?;
        let serialization = serialization("text/n3")?;
        let n3 = merged.serialize(&serialization, Vec::new()).await?;
        let text = std::str::from_utf8(&n3)?;
        // RDFLib and other N3 readers refuse the `PREFIX` of Turtle.
        assert!(
            text.contains("@prefix ex: <https://example.org/> ."),
            "{text}"
        );
        assert!(!text.contains("PREFIX"), "{text}");
        assert!(text.contains("ex:s"), "{text}");
        let quads =
            RdfDocument::new(&n3, serialization.syntax, "https://example.org/")
                .quads()
                .await?;
        assert_eq!(quads.len(), 4, "{text}");
        Ok(())
    }
}
