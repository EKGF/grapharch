//! Writes the dataset's own statements as one RDF 1.1 document.
use {
    super::{Prefixes, RdfCodecError, RdfSyntax, RdfWriter, TermBridge},
    iri_rfc3987::Iri,
    oxrdf::Quad,
    tokio::io::AsyncWrite,
};

/// The scope of the blank nodes of a written document, whose labels the
/// dataset already keeps apart.
const SCOPE: &str = "urn:grapharch:dataset";

/// A streaming writer of dataset quads, awaiting the sink for each.
pub struct DatasetWriter<W> {
    writer: RdfWriter<W>,
    bridge: TermBridge,
}

impl<W: AsyncWrite + Unpin> DatasetWriter<W> {
    /// Write a document in `syntax` to `sink`, its terms under `prefixes`.
    pub async fn new(
        sink: W,
        syntax: RdfSyntax,
        prefixes: &Prefixes,
    ) -> Result<Self, RdfCodecError> {
        let scope = Iri::parse_owned(SCOPE.to_owned())
            .map_err(|_| RdfCodecError::Unrepresentable("the blank scope"))?;
        Ok(Self {
            writer: RdfWriter::rdf11(sink, syntax, &scope, prefixes).await?,
            bridge: TermBridge::new(scope),
        })
    }

    /// Write one statement. A statement in a named graph is refused by a
    /// syntax that holds a single graph.
    pub async fn write(&mut self, quad: &Quad) -> Result<(), RdfCodecError> {
        self.writer.write(&self.bridge.model_quad(quad)?).await
    }

    /// End the document, flush the sink and return it.
    pub async fn finish(self) -> Result<W, RdfCodecError> {
        self.writer.finish().await
    }
}
