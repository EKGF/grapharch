//! One streaming writer over the RDF syntaxes the Legra codecs write:
//! N-Triples, N-Quads, Turtle, TriG, N3, RDF/XML and JSON-LD.
use {
    super::{Prefixes, RdfCodecError, RdfSyntax, n3_writer::N3Writer},
    iri_rfc3987::Iri,
    rdf_structural_model::{self as model, DatasetItem},
    std::num::NonZeroUsize,
    tokio::io::{AsyncWrite, AsyncWriteExt},
};

/// The bytes one written statement may take.
const ITEM_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).unwrap();

/// The bytes one written statement of collected sources may take: a source may
/// be one literal, each character of which takes at most six bytes escaped.
const SOURCE_ITEM_BYTES: NonZeroUsize =
    NonZeroUsize::new(6 * crate::MAX_RDF_BYTES as usize + (1 << 20)).unwrap();

/// The deepest triple-term nesting a line writer accepts.
const DEPTH: usize = 32;

/// The most prefixes one written Turtle, TriG or N3 document declares.
const PREFIXES: usize = 4096;

enum Codec<W> {
    Line {
        writer: Box<rdf_line_codec::LineWriter<W>>,
        quads:  bool,
    },
    Turtle {
        writer: Box<rdf_turtle_codec::TurtleWriter<W>>,
        trig:   bool,
    },
    N3(Box<N3Writer<W>>),
    RdfXml(Box<rdf_xml_codec::Writer<W>>),
    JsonLd(Box<rdf_jsonld_codec::JsonLdWriter<W>>),
}

/// Writes statements as one RDF document, awaiting the sink for each.
pub struct RdfWriter<W> {
    codec:  Codec<W>,
    syntax: RdfSyntax,
}

impl<W: AsyncWrite + Unpin> RdfWriter<W> {
    /// Write a document in `syntax` to `sink`. Every blank node written must
    /// belong to `scope`.
    pub fn new(
        sink: W,
        syntax: RdfSyntax,
        scope: &Iri<String>,
    ) -> Result<Self, RdfCodecError> {
        let codec = match syntax {
            RdfSyntax::NTriples | RdfSyntax::NQuads => {
                Codec::Line {
                    writer: Box::new(rdf_line_codec::LineWriter::new(
                        sink,
                        rdf_line_codec::RdfVersion::V12,
                        ITEM_BYTES,
                        DEPTH,
                    )),
                    quads:  syntax == RdfSyntax::NQuads,
                }
            },
            RdfSyntax::Turtle | RdfSyntax::TriG => {
                Codec::Turtle {
                    writer: Box::new(rdf_turtle_codec::TurtleWriter::new(
                        sink,
                        scope.clone(),
                        rdf_turtle_codec::RdfVersion::V12,
                        ITEM_BYTES,
                    )),
                    trig:   syntax == RdfSyntax::TriG,
                }
            },
            RdfSyntax::RdfXml => {
                Codec::RdfXml(Box::new(rdf_xml_codec::Writer::new(
                    sink, ITEM_BYTES,
                )))
            },
            RdfSyntax::JsonLd => {
                let writer = rdf_jsonld_codec::JsonLdWriter::new(
                    sink,
                    rdf_jsonld_codec::WriteOptions {
                        scope:            scope.clone(),
                        max_item_bytes:   ITEM_BYTES.get(),
                        use_rdf_type:     false,
                        use_native_types: false,
                        rdf_direction:    None,
                    },
                );
                Codec::JsonLd(Box::new(writer.grouping_subjects()))
            },
            RdfSyntax::HtmlRdfa | RdfSyntax::XhtmlRdfa | RdfSyntax::N3 => {
                return Err(RdfCodecError::Unrepresentable(
                    "a syntax the RDF codecs do not write",
                ));
            },
        };
        Ok(Self { codec, syntax })
    }

    /// Write an RDF 1.1 document in `syntax` to `sink`, naming its terms
    /// under `prefixes` where the syntax and its codec allow it. Every blank
    /// node written must belong to `scope`; the line syntaxes keep their
    /// labels.
    pub async fn rdf11(
        sink: W,
        syntax: RdfSyntax,
        scope: &Iri<String>,
        prefixes: &Prefixes,
    ) -> Result<Self, RdfCodecError> {
        let codec = match syntax {
            RdfSyntax::NTriples | RdfSyntax::NQuads => {
                Codec::Line {
                    writer: Box::new(
                        // Tabs are written as escapes only by the RDF 1.2
                        // lines, which announce no version.
                        rdf_line_codec::LineWriter::preserving_blank_node_labels(
                            sink,
                            rdf_line_codec::RdfVersion::V12,
                            SOURCE_ITEM_BYTES,
                            DEPTH,
                            scope.clone(),
                        ),
                    ),
                    quads:  syntax == RdfSyntax::NQuads,
                }
            },
            RdfSyntax::Turtle | RdfSyntax::TriG => {
                let mut writer =
                    Box::new(rdf_turtle_codec::TurtleWriter::with_limits(
                        sink,
                        scope.clone(),
                        rdf_turtle_codec::RdfVersion::V11,
                        rdf_turtle_codec::WriterLimits {
                            item_bytes: SOURCE_ITEM_BYTES,
                            prefixes:   PREFIXES,
                        },
                    ));
                for (label, namespace) in prefixes.turtle().take(PREFIXES) {
                    writer
                        .write_prefix(&label, &namespace)
                        .await
                        .map_err(|e| RdfCodecError::invalid(syntax, e))?;
                }
                Codec::Turtle { writer, trig: syntax == RdfSyntax::TriG }
            },
            RdfSyntax::N3 => {
                Codec::N3(Box::new(
                    N3Writer::new(
                        sink,
                        scope.clone(),
                        SOURCE_ITEM_BYTES,
                        prefixes,
                        PREFIXES,
                    )
                    .await?,
                ))
            },
            RdfSyntax::RdfXml => {
                Codec::RdfXml(Box::new(
                    rdf_xml_codec::Writer::new(sink, SOURCE_ITEM_BYTES)
                        .with_prefixes(prefixes.map())
                        .map_err(|e| RdfCodecError::invalid(syntax, e))?,
                ))
            },
            RdfSyntax::JsonLd | RdfSyntax::HtmlRdfa | RdfSyntax::XhtmlRdfa => {
                return Self::new(sink, syntax, scope)
            },
        };
        Ok(Self { codec, syntax })
    }

    /// Whether the syntax can hold named graphs.
    pub fn holds_datasets(&self) -> bool { self.syntax.holds_datasets() }

    /// Write one statement. A statement in a named graph is refused by a
    /// syntax that holds a single graph.
    pub async fn write(
        &mut self,
        quad: &model::Quad,
    ) -> Result<(), RdfCodecError> {
        let syntax = self.syntax;
        if !syntax.holds_datasets() &&
            !matches!(quad.graph(), model::GraphName::Default)
        {
            return Err(RdfCodecError::Unrepresentable(
                "a named graph in a syntax that holds one graph",
            ));
        }
        match &mut self.codec {
            Codec::Line { writer, quads } => {
                if *quads {
                    writer
                        .stage_nquad(quad)
                        .map_err(|e| RdfCodecError::invalid(syntax, e))?;
                } else {
                    writer
                        .stage_ntriple(quad.triple())
                        .map_err(|e| RdfCodecError::invalid(syntax, e))?;
                }
                writer
                    .flush()
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))
            },
            Codec::Turtle { writer, trig } => {
                if *trig {
                    writer
                        .write_dataset_item(&DatasetItem::Quad(quad.clone()))
                        .await
                        .map_err(|e| RdfCodecError::invalid(syntax, e))
                } else {
                    writer
                        .write_triple(quad.triple())
                        .await
                        .map_err(|e| RdfCodecError::invalid(syntax, e))
                }
            },
            Codec::N3(writer) => writer.write(quad.triple()).await,
            Codec::RdfXml(writer) => {
                writer
                    .write(quad.triple())
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))
            },
            Codec::JsonLd(writer) => {
                writer
                    .write_quad(quad)
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))
            },
        }
    }

    /// End the document, flush the sink and return it.
    pub async fn finish(self) -> Result<W, RdfCodecError> {
        let syntax = self.syntax;
        let mut sink = match self.codec {
            Codec::Line { mut writer, .. } => {
                writer
                    .flush()
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))?;
                writer
                    .into_inner()
                    .map_err(|e| RdfCodecError::invalid(syntax, e))?
            },
            Codec::Turtle { writer, .. } => {
                writer
                    .finish()
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))?
            },
            Codec::N3(writer) => writer.finish().await?,
            Codec::RdfXml(writer) => {
                writer
                    .finish()
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))?
            },
            Codec::JsonLd(writer) => {
                writer
                    .finish()
                    .await
                    .map_err(|e| RdfCodecError::invalid(syntax, e))?
            },
        };
        sink.flush().await?;
        Ok(sink)
    }
}
