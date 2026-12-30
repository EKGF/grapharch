//! One pull reader over every RDF syntax: each `next_quad` awaits the
//! codec for exactly one statement, so the caller's awaited write applies
//! back-pressure all the way to the input.
use {
    super::{Prefixes, RdfCodecError, RdfSyntax, TermBridge, n3::N3Reader},
    iri_rfc3987::Iri,
    oxrdf::Quad,
    rdf_structural_model::{self as model, DatasetItem},
    rdf_xml_codec::CharacterEncoding,
    std::num::NonZeroUsize,
    tokio::io::AsyncRead,
};

/// Codec bounds of one read.
#[derive(Clone, Copy, Debug)]
pub struct ReadBounds {
    /// The most bytes the document may hold.
    pub document_bytes: NonZeroUsize,
    /// The most bytes one token, record or literal may hold.
    pub item_bytes:     NonZeroUsize,
    /// The deepest nesting of markup or RDF structures.
    pub depth:          NonZeroUsize,
    /// The most prefix bindings a Turtle or TriG document may declare, and
    /// about the most of an RDF/XML document.
    pub prefixes:       usize,
}

impl ReadBounds {
    /// Bounds for a document of at most `document_bytes`.
    pub const fn for_document(document_bytes: NonZeroUsize) -> Self {
        Self {
            document_bytes,
            item_bytes: document_bytes,
            depth: NonZeroUsize::new(64).unwrap(),
            prefixes: 4096,
        }
    }

    /// Bounds for a document of any size, of which only one item of at most
    /// `item_bytes` is held at a time.
    pub const fn streamed(item_bytes: NonZeroUsize) -> Self {
        Self {
            item_bytes,
            ..Self::for_document(NonZeroUsize::MAX)
        }
    }

    /// The room for the prefixes of a document whose reader counts their
    /// bytes, bookkeeping included, instead of their number.
    fn prefix_bytes(&self) -> NonZeroUsize {
        /// A long namespace and the bookkeeping of its binding.
        const BINDING: usize = 256;
        NonZeroUsize::new(self.prefixes.saturating_mul(BINDING))
            .unwrap_or(NonZeroUsize::MIN)
    }
}

/// The state of an N-Triples or N-Quads document.
struct LineReader<R: AsyncRead + Unpin> {
    records: rdf_line_codec::RecordReader<R>,
    syntax:  rdf_line_codec::LineSyntax,
    quads:   bool,
}

enum Codec<R: AsyncRead + Unpin> {
    Line(Box<LineReader<R>>),
    Turtle(Box<rdf_turtle_codec::TurtleReader<R>>),
    RdfXml(Box<rdf_xml_codec::RdfXmlReader<R>>),
    JsonLd(Box<rdf_jsonld_codec::JsonLdReader<R>>),
    Html(Box<rdf_rdfa_codec::HtmlReader<R>>),
    Xhtml(Box<rdf_rdfa_codec::XhtmlReader<R>>),
    N3(Box<N3Reader<R>>),
}

/// Reads one RDF document as dataset quads.
pub struct QuadReader<R: AsyncRead + Unpin> {
    codec:  Codec<R>,
    syntax: RdfSyntax,
}

impl<R: AsyncRead + Unpin> QuadReader<R> {
    /// Read `input` as `syntax`, resolving relative IRIs against `base`.
    /// The base also scopes the document's blank nodes.
    pub fn new(
        input: R,
        syntax: RdfSyntax,
        base: &str,
        bounds: ReadBounds,
    ) -> Result<Self, RdfCodecError> {
        Self::encoded(input, syntax, None, base, bounds)
    }

    /// Like [`Self::new`], for a document that is known from outside it to
    /// be in `encoding`. Only RDF/XML can be in another one than UTF-8.
    pub(super) fn encoded(
        input: R,
        syntax: RdfSyntax,
        encoding: Option<CharacterEncoding>,
        base: &str,
        bounds: ReadBounds,
    ) -> Result<Self, RdfCodecError> {
        let base_iri = Iri::parse_owned(base.to_owned()).map_err(|_| {
            RdfCodecError::invalid(syntax, format!("invalid base IRI {base}"))
        })?;
        let scope = base_iri.clone();
        let codec = match syntax {
            RdfSyntax::NTriples | RdfSyntax::NQuads => {
                Codec::Line(Box::new(LineReader {
                    records: rdf_line_codec::RecordReader::new(
                        input,
                        bounds.item_bytes,
                    ),
                    syntax:  rdf_line_codec::LineSyntax::new(
                        scope,
                        rdf_line_codec::RdfVersion::V12,
                        rdf_structural_model::MAX_TRIPLE_TERM_DEPTH.get(),
                    ),
                    quads:   syntax == RdfSyntax::NQuads,
                }))
            },
            RdfSyntax::Turtle | RdfSyntax::TriG => {
                Codec::Turtle(Box::new(
                    rdf_turtle_codec::TurtleReader::new(
                        input,
                        if syntax == RdfSyntax::TriG {
                            rdf_turtle_codec::Syntax::TriG
                        } else {
                            rdf_turtle_codec::Syntax::Turtle
                        },
                        rdf_turtle_codec::RdfVersion::V12,
                        scope,
                        rdf_turtle_codec::ReadLimits {
                            token_bytes: bounds.item_bytes,
                            prefixes:    bounds.prefixes,
                        },
                    )
                    .with_base(base_iri)
                    .map_err(|error| RdfCodecError::invalid(syntax, error))?,
                ))
            },
            RdfSyntax::RdfXml => {
                let mut config = rdf_xml_codec::Config::new(
                    scope,
                    base_iri,
                    bounds.document_bytes,
                )
                .with_max_depth(bounds.depth)
                .with_declared_prefixes(bounds.prefix_bytes());
                if let Some(encoding) = encoding {
                    config = config.with_encoding(encoding);
                }
                Codec::RdfXml(Box::new(rdf_xml_codec::RdfXmlReader::new(
                    input, config,
                )))
            },
            RdfSyntax::JsonLd => {
                let mut options = rdf_jsonld_codec::ReadOptions::new(scope);
                options.base = Some(base_iri);
                options.max_bytes = bounds.document_bytes.get();
                Codec::JsonLd(Box::new(
                    rdf_jsonld_codec::JsonLdReader::new(input, options)
                        .map_err(|error| {
                            RdfCodecError::invalid(syntax, error)
                        })?,
                ))
            },
            RdfSyntax::HtmlRdfa | RdfSyntax::XhtmlRdfa => {
                let config = rdf_rdfa_codec::Config::new(
                    base_iri,
                    rdf_rdfa_codec::ByteLimit::new(bounds.document_bytes),
                    bounds.depth,
                )
                .with_blank_node_scope(scope);
                if syntax == RdfSyntax::HtmlRdfa {
                    Codec::Html(Box::new(rdf_rdfa_codec::HtmlReader::new(
                        input, &config,
                    )))
                } else {
                    Codec::Xhtml(Box::new(rdf_rdfa_codec::XhtmlReader::new(
                        input, &config,
                    )))
                }
            },
            RdfSyntax::N3 => {
                Codec::N3(Box::new(N3Reader::new(input, base_iri, bounds)))
            },
        };
        Ok(Self { codec, syntax })
    }

    /// The syntax the document is read as.
    pub fn syntax(&self) -> RdfSyntax { self.syntax }

    /// The prefixes the document has declared so far: all of them after its
    /// last statement, and those before the failure after an error. Turtle,
    /// TriG, N3, RDF/XML and JSON-LD documents declare prefixes; those of
    /// RDFa belong to its elements and are not reported.
    pub fn prefixes(&self) -> Prefixes {
        let mut prefixes = Prefixes::default();
        let mut declare = |(label, namespace): (&str, &str)| {
            prefixes.declare(label, namespace);
        };
        match &self.codec {
            Codec::Turtle(reader) => reader.prefixes().for_each(&mut declare),
            Codec::JsonLd(reader) => reader.prefixes().for_each(&mut declare),
            Codec::N3(reader) => reader.prefixes().for_each(&mut declare),
            Codec::RdfXml(reader) => {
                reader
                    .declared_prefixes()
                    .map(|(label, namespace)| {
                        (label.as_str(), namespace.as_str())
                    })
                    .for_each(&mut declare);
            },
            Codec::Line(_) | Codec::Html(_) | Codec::Xhtml(_) => {},
        }
        prefixes
    }

    /// The next statement, or `None` at the end of the document. A failure
    /// is terminal.
    pub async fn next_quad(&mut self) -> Result<Option<Quad>, RdfCodecError> {
        let quad = self.next_model_quad().await?;
        quad.map(|quad| TermBridge::quad(&quad)).transpose()
    }

    fn default_graph(triple: model::Triple) -> model::Quad {
        model::Quad::new(triple, model::GraphName::Default)
    }

    /// The next statement in the codecs' structural model, its blank nodes
    /// in the scope of the base, or `None` at the end of the document.
    pub async fn next_model_quad(
        &mut self,
    ) -> Result<Option<model::Quad>, RdfCodecError> {
        let syntax = self.syntax;
        let invalid = |error: &dyn std::fmt::Display| {
            RdfCodecError::invalid(syntax, error)
        };
        match &mut self.codec {
            Codec::Line(reader) => {
                let LineReader { records, syntax: line, quads } = &mut **reader;
                let next = if *quads {
                    line.next_nquad(records).await
                } else {
                    line.next_ntriple(records)
                        .await
                        .map(|triple| triple.map(Self::default_graph))
                };
                match next {
                    Ok(statement) => Ok(statement),
                    Err(rdf_line_codec::LineError::Record(
                        rdf_line_codec::RecordError::Io(error),
                    )) => Err(RdfCodecError::Io(error)),
                    Err(error) => Err(invalid(&error)),
                }
            },
            Codec::Turtle(reader) => {
                loop {
                    match reader.next_item().await {
                        Ok(Some(DatasetItem::Quad(quad))) => {
                            return Ok(Some(quad))
                        },
                        // A declared, possibly empty, graph carries no
                        // statement.
                        Ok(Some(DatasetItem::Graph(_))) => {},
                        Ok(None) => return Ok(None),
                        Err(rdf_turtle_codec::ReadError::Io(error)) => {
                            return Err(RdfCodecError::Io(error))
                        },
                        Err(error) => return Err(invalid(&error)),
                    }
                }
            },
            Codec::RdfXml(reader) => {
                match reader.next_triple().await {
                    Ok(triple) => Ok(triple.map(Self::default_graph)),
                    Err(rdf_xml_codec::Error::Io(error)) => {
                        Err(RdfCodecError::Io(std::io::Error::new(
                            error.kind(),
                            error.to_string(),
                        )))
                    },
                    Err(error) => Err(invalid(&error)),
                }
            },
            Codec::JsonLd(reader) => {
                match reader.next_quad().await {
                    Ok(quad) => Ok(quad),
                    Err(rdf_jsonld_codec::DecodeError::Io(error)) => {
                        Err(RdfCodecError::Io(error))
                    },
                    Err(error) => Err(invalid(&error)),
                }
            },
            Codec::Html(reader) => Self::rdfa(reader.next().await, syntax),
            Codec::Xhtml(reader) => Self::rdfa(reader.next().await, syntax),
            Codec::N3(reader) => {
                Ok(reader.next().await?.map(Self::default_graph))
            },
        }
    }

    fn rdfa(
        next: Result<Option<model::Triple>, rdf_rdfa_codec::Error>,
        syntax: RdfSyntax,
    ) -> Result<Option<model::Quad>, RdfCodecError> {
        match next {
            Ok(triple) => Ok(triple.map(Self::default_graph)),
            Err(rdf_rdfa_codec::Error::Io(error)) => {
                Err(RdfCodecError::Io(error))
            },
            Err(error) => Err(RdfCodecError::invalid(syntax, error)),
        }
    }
}
