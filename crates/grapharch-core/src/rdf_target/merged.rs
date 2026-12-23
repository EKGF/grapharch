//! The merged statements of an RDF target's sources, in deterministic order,
//! serialized once per declared format.
use {
    super::{format::Serialization, source_text::SourceText},
    crate::rdf_codec::{DatasetWriter, Prefixes},
    anyhow::{Result, ensure},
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
        crate::{
            rdf_codec::{RdfDocument, RdfSyntax},
            rdf_target::names::{FileExtension, MediaType},
        },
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
    async fn a_declared_n3_format_is_written_as_turtle() -> Result<()> {
        let source = SourceText::new(
            "@prefix ex: <https://example.org/> . ex:s ex:p ex:o .".into(),
            "text/turtle",
            "https://example.org/",
        )?;
        let merged = MergedSources::parse(&[source]).await?;
        let turtle = merged
            .serialize(&serialization("text/turtle")?, Vec::new())
            .await?;
        let n3 = merged
            .serialize(&serialization("text/n3")?, Vec::new())
            .await?;
        assert_eq!(n3, turtle);
        assert!(String::from_utf8(n3)?.contains("ex:s"));
        Ok(())
    }
}
