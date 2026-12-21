//! One pull reader over the OWL 2 structural syntaxes.
use {
    super::{OwlCodecError, OwlEvent, json::JsonReader},
    crate::rdf_codec::OwlSyntax,
    iri_rfc3987::Iri,
    std::num::NonZeroUsize,
    tokio::io::AsyncRead,
};

/// Codec bounds of one OWL read.
#[derive(Clone, Copy, Debug)]
pub struct OwlReadBounds {
    /// The most bytes the document may hold.
    pub document_bytes: NonZeroUsize,
    /// The most bytes one token, event or expanded IRI may hold.
    pub item_bytes:     NonZeroUsize,
    /// The most prefix declarations.
    pub prefixes:       NonZeroUsize,
}

impl OwlReadBounds {
    /// Bounds for a document of at most `document_bytes`.
    pub const fn for_document(document_bytes: NonZeroUsize) -> Self {
        Self {
            document_bytes,
            item_bytes: NonZeroUsize::new(1 << 20).unwrap(),
            prefixes: NonZeroUsize::new(4096).unwrap(),
        }
    }
}

enum Codec<R> {
    Functional(Box<owl_functional_codec::FunctionalReader<R>>),
    Manchester(Box<owl_manchester_codec::ManchesterReader<R>>),
    OwlXml(Box<owl_xml_codec::OwlXmlReader<R>>),
    Json(Box<JsonReader<R>>),
}

/// Reads one OWL 2 document as [`OwlEvent`]s.
pub struct OwlReader<R> {
    codec:  Codec<R>,
    syntax: OwlSyntax,
    ended:  bool,
}

impl<R: AsyncRead + Unpin + Send> OwlReader<R> {
    /// Read `input` as `syntax`. The base IRI resolves relative OWL/XML IRIs
    /// and scopes the document's anonymous individuals.
    pub fn new(
        input: R,
        syntax: OwlSyntax,
        base: &str,
        bounds: OwlReadBounds,
    ) -> Result<Self, OwlCodecError> {
        let base = Iri::parse_owned(base.to_owned()).map_err(|(_, base)| {
            OwlCodecError::invalid(syntax, format!("invalid base IRI {base}"))
        })?;
        let codec = match syntax {
            OwlSyntax::Functional => {
                Codec::Functional(Box::new(
                    owl_functional_codec::FunctionalReader::new(
                        input,
                        owl_functional_codec::Limits {
                            token_bytes: bounds.item_bytes,
                            prefixes:    bounds.prefixes.get(),
                        },
                    )
                    .with_blank_node_scope(base),
                ))
            },
            OwlSyntax::Manchester => {
                Codec::Manchester(Box::new(
                    owl_manchester_codec::ManchesterReader::new(
                        input,
                        owl_manchester_codec::DocumentLimits {
                            token_bytes: bounds.item_bytes,
                            prefixes:    bounds.prefixes.get(),
                        },
                    )
                    .with_blank_scope(base),
                ))
            },
            OwlSyntax::OwlXml => {
                Codec::OwlXml(Box::new(owl_xml_codec::OwlXmlReader::new(
                    input,
                    owl_xml_codec::Config::new(
                        base.clone(),
                        bounds.document_bytes,
                    )
                    .with_state_limits(bounds.item_bytes, bounds.prefixes)
                    .with_blank_node_scope(base),
                )))
            },
            OwlSyntax::OwlJson | OwlSyntax::OwlJsonLines => {
                Codec::Json(Box::new(JsonReader::new(
                    input, syntax, base, bounds,
                )))
            },
        };
        Ok(Self { codec, syntax, ended: false })
    }

    /// The syntax the document is read as.
    pub fn syntax(&self) -> OwlSyntax { self.syntax }

    /// The next event, or `None` once the whole document was accepted. A
    /// failure is terminal.
    pub async fn next_event(
        &mut self,
    ) -> Result<Option<OwlEvent>, OwlCodecError> {
        if self.ended {
            return Ok(None)
        }
        let syntax = self.syntax;
        let event = match &mut self.codec {
            Codec::Functional(reader) => {
                match reader.next_event().await {
                    Ok(Some(event)) => OwlEvent::functional(event),
                    Ok(None) => {
                        return Err(OwlCodecError::invalid(
                            syntax,
                            "the document ended before its ontology closed",
                        ))
                    },
                    Err(owl_functional_codec::ReadError::Io(error)) => {
                        return Err(OwlCodecError::Io(error))
                    },
                    Err(error) => {
                        return Err(OwlCodecError::invalid(syntax, error))
                    },
                }
            },
            Codec::Manchester(reader) => {
                match reader.next_event().await {
                    Ok(Some(event)) => OwlEvent::manchester(event),
                    Ok(None) => {
                        return Err(OwlCodecError::invalid(
                            syntax,
                            "the document ended before its last frame closed",
                        ))
                    },
                    Err(owl_manchester_codec::ReadError::Io(error)) => {
                        return Err(OwlCodecError::Io(error))
                    },
                    Err(error) => {
                        return Err(OwlCodecError::invalid(syntax, error))
                    },
                }
            },
            Codec::OwlXml(reader) => {
                match reader.next_event().await {
                    Ok(event) => event.map(OwlEvent::owl_xml),
                    Err(owl_xml_codec::Error::Io(error)) => {
                        return Err(OwlCodecError::Io(std::io::Error::new(
                            error.kind(),
                            error.to_string(),
                        )))
                    },
                    Err(error) => {
                        return Err(OwlCodecError::invalid(syntax, error))
                    },
                }
            },
            Codec::Json(reader) => reader.next_event().await?,
        };
        if event.is_none() {
            self.ended = true;
        }
        Ok(event)
    }
}
