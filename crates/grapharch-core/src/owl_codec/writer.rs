//! One streaming writer over the OWL 2 structural syntaxes.
use {
    super::{OwlCodecError, OwlEvent, json::JsonWriter},
    crate::rdf_codec::OwlSyntax,
    iri_rfc3987::Iri,
    owl_structural_model::{AnnotationSubject, Axiom, Entity, EntityKind},
    std::{collections::HashMap, num::NonZeroUsize},
    tokio::io::{AsyncWrite, AsyncWriteExt},
};

/// The bytes one written event may take.
const EVENT_BYTES: NonZeroUsize = NonZeroUsize::new(1 << 20).unwrap();

/// The prefix declarations one document may carry.
const PREFIXES: usize = 4096;

/// The prefixes OWL 2 Functional-Style Syntax predeclares; a document
/// redeclaring them is refused, so they are never written.
pub(super) const PREDECLARED: [&str; 4] = ["owl", "rdf", "rdfs", "xsd"];

enum Codec<W> {
    Functional(Box<owl_functional_codec::FunctionalWriter<W>>),
    Manchester {
        writer:   Box<owl_manchester_codec::ManchesterWriter<W>>,
        /// The entities the document declared, to reopen the frame of an
        /// annotation assertion written after its entity's frame closed.
        /// bounded: one entry per declared entity of one document.
        declared: HashMap<Iri<String>, EntityKind>,
    },
    OwlXml(Box<owl_xml_codec::OwlXmlWriter<W>>),
    Json(Box<JsonWriter<W>>),
}

/// Writes [`OwlEvent`]s as one OWL 2 document, awaiting the sink for each
/// event.
pub struct OwlWriter<W> {
    codec:  Codec<W>,
    syntax: OwlSyntax,
    header: Header,
}

/// The prefixes and ontology identity held back until the header is
/// complete: the syntaxes order them differently (OWL/XML declares its
/// prefixes inside the ontology element, the others before it).
#[derive(Default)]
struct Header {
    /// bounded: at most `PREFIXES` declarations.
    prefixes: Vec<OwlEvent>,
    ontology: Option<OwlEvent>,
    written:  bool,
}

impl<W: AsyncWrite + Unpin> OwlWriter<W> {
    /// Write a document in `syntax` to `sink`. The base IRI scopes its
    /// anonymous individuals.
    pub fn new(
        sink: W,
        syntax: OwlSyntax,
        base: &Iri<String>,
    ) -> Result<Self, OwlCodecError> {
        let codec = match syntax {
            OwlSyntax::Functional => {
                Codec::Functional(Box::new(
                    owl_functional_codec::FunctionalWriter::new(
                        sink,
                        owl_functional_codec::WriteLimits {
                            event_bytes: EVENT_BYTES,
                            prefixes:    PREFIXES,
                        },
                    ),
                ))
            },
            OwlSyntax::Manchester => {
                Codec::Manchester {
                    writer:   Box::new(
                        owl_manchester_codec::ManchesterWriter::new(
                            sink,
                            owl_manchester_codec::RenderLimits {
                                output_bytes: EVENT_BYTES,
                                iri_bytes:    EVENT_BYTES,
                                depth:        32,
                            },
                        )
                        .map_err(|error| OwlCodecError::invalid(syntax, error))?
                        .with_blank_scope(base.clone()),
                    ),
                    declared: HashMap::new(),
                }
            },
            OwlSyntax::OwlXml => {
                Codec::OwlXml(Box::new(owl_xml_codec::OwlXmlWriter::new(
                    sink,
                    owl_xml_codec::WriteLimits {
                        event_bytes: EVENT_BYTES,
                        prefixes:    PREFIXES,
                    },
                )))
            },
            OwlSyntax::OwlJson | OwlSyntax::OwlJsonLines => {
                Codec::Json(Box::new(JsonWriter::new(sink, syntax)))
            },
        };
        Ok(Self { codec, syntax, header: Header::default() })
    }

    /// Write one event.
    pub async fn write(
        &mut self,
        event: &OwlEvent,
    ) -> Result<(), OwlCodecError> {
        if !self.header.written {
            match event {
                OwlEvent::Prefix { .. } => {
                    if self.header.prefixes.len() == PREFIXES {
                        return Err(OwlCodecError::invalid(
                            self.syntax,
                            "too many prefix declarations",
                        ));
                    }
                    self.header.prefixes.push(event.clone());
                    return Ok(());
                },
                OwlEvent::Ontology(_) => {
                    if self.header.ontology.replace(event.clone()).is_some() {
                        return Err(OwlCodecError::invalid(
                            self.syntax,
                            "a document declares more than one ontology",
                        ));
                    }
                    return Ok(());
                },
                _ => self.write_header().await?,
            }
        }
        self.write_now(event).await
    }

    /// Write the held-back prefixes and ontology in the syntax's order.
    async fn write_header(&mut self) -> Result<(), OwlCodecError> {
        self.header.written = true;
        let ontology = self.header.ontology.take().ok_or_else(|| {
            OwlCodecError::invalid(
                self.syntax,
                "a document must declare its ontology first",
            )
        })?;
        let prefixes = std::mem::take(&mut self.header.prefixes);
        if self.syntax == OwlSyntax::OwlXml {
            self.write_now(&ontology).await?;
        }
        for prefix in &prefixes {
            self.write_now(prefix).await?;
        }
        if self.syntax != OwlSyntax::OwlXml {
            self.write_now(&ontology).await?;
        }
        Ok(())
    }

    async fn write_now(
        &mut self,
        event: &OwlEvent,
    ) -> Result<(), OwlCodecError> {
        let syntax = self.syntax;
        match &mut self.codec {
            Codec::Functional(writer) => {
                use owl_functional_codec::Event;
                let event = match event.clone() {
                    OwlEvent::Prefix { name, .. }
                        if PREDECLARED.contains(&name.as_str()) =>
                    {
                        return Ok(());
                    },
                    OwlEvent::Prefix { name, namespace } => {
                        Event::Prefix { name, namespace }
                    },
                    OwlEvent::Ontology(id) => Event::Ontology(id),
                    OwlEvent::Import(import) => {
                        Event::Import(import.iri().clone())
                    },
                    OwlEvent::OntologyAnnotation(annotation) => {
                        Event::OntologyAnnotation(annotation)
                    },
                    OwlEvent::Axiom(axiom) => Event::Axiom(axiom),
                };
                writer
                    .write_event(&event)
                    .await
                    .map_err(|e| OwlCodecError::invalid(syntax, e))
            },
            Codec::Manchester { writer, declared } => {
                use owl_manchester_codec::DocumentEvent as Event;
                let event = match event.clone() {
                    OwlEvent::Prefix { name, namespace } => {
                        Event::Prefix { name, namespace }
                    },
                    OwlEvent::Ontology(id) => Event::Ontology(id),
                    OwlEvent::Import(import) => {
                        Event::Import(import.iri().clone())
                    },
                    OwlEvent::OntologyAnnotation(annotation) => {
                        Event::OntologyAnnotation(annotation)
                    },
                    OwlEvent::Axiom(axiom) => {
                        if let Axiom::Declaration { entity, .. } =
                            axiom.as_ref()
                        {
                            declared
                                .insert(entity.iri().clone(), entity.kind());
                        }
                        Event::Axiom(axiom)
                    },
                };
                match writer.write_event(&event).await {
                    Err(
                        owl_manchester_codec::WriteError::UnframedAnnotation,
                    ) => {
                        // Reopen the entity's frame with its declaration.
                        let Event::Axiom(axiom) = &event else {
                            return Err(OwlCodecError::invalid(
                                syntax,
                                owl_manchester_codec::WriteError::UnframedAnnotation,
                            ));
                        };
                        let Axiom::AnnotationAssertion {
                            subject: AnnotationSubject::Iri(subject),
                            ..
                        } = axiom.as_ref()
                        else {
                            return Err(OwlCodecError::invalid(
                                syntax,
                                owl_manchester_codec::WriteError::UnframedAnnotation,
                            ));
                        };
                        let Some(kind) = declared.get(subject) else {
                            return Err(OwlCodecError::invalid(
                                syntax,
                                owl_manchester_codec::WriteError::UnframedAnnotation,
                            ));
                        };
                        writer
                            .write_event(&Event::Axiom(Box::new(
                                Axiom::declaration(Entity::new(
                                    *kind,
                                    subject.clone(),
                                )),
                            )))
                            .await
                            .map_err(|e| OwlCodecError::invalid(syntax, e))?;
                        writer
                            .write_event(&event)
                            .await
                            .map_err(|e| OwlCodecError::invalid(syntax, e))
                    },
                    other => {
                        other.map_err(|e| OwlCodecError::invalid(syntax, e))
                    },
                }
            },
            Codec::OwlXml(writer) => {
                use owl_xml_codec::OntologyEvent as Event;
                let event = match event.clone() {
                    OwlEvent::Prefix { name, namespace } => {
                        Event::Prefix {
                            name: iri_namespace::PrefixLabel::try_new(name)
                                .map_err(|e| {
                                    OwlCodecError::invalid(syntax, e)
                                })?,
                            iri:  namespace,
                        }
                    },
                    OwlEvent::Ontology(id) => Event::Ontology(id),
                    OwlEvent::Import(import) => {
                        Event::Import(import.iri().clone())
                    },
                    OwlEvent::OntologyAnnotation(annotation) => {
                        Event::OntologyAnnotation(annotation)
                    },
                    OwlEvent::Axiom(axiom) => Event::Axiom(axiom),
                };
                writer
                    .write_event(&event)
                    .await
                    .map_err(|e| OwlCodecError::invalid(syntax, e))
            },
            Codec::Json(writer) => writer.write(event.clone()).await,
        }
    }

    /// End the document and flush the sink.
    pub async fn finish(mut self) -> Result<(), OwlCodecError> {
        if !self.header.written {
            self.write_header().await?;
        }
        let syntax = self.syntax;
        let mut sink = match self.codec {
            Codec::Functional(mut writer) => {
                writer
                    .write_event(&owl_functional_codec::Event::End)
                    .await
                    .map_err(|e| OwlCodecError::invalid(syntax, e))?;
                writer.into_inner()
            },
            Codec::Manchester { mut writer, .. } => {
                writer
                    .write_event(&owl_manchester_codec::DocumentEvent::End)
                    .await
                    .map_err(|e| OwlCodecError::invalid(syntax, e))?;
                writer
                    .finish()
                    .map_err(|e| OwlCodecError::invalid(syntax, e))?
            },
            Codec::OwlXml(mut writer) => {
                writer
                    .finish()
                    .await
                    .map_err(|e| OwlCodecError::invalid(syntax, e))?;
                writer.into_inner()
            },
            Codec::Json(writer) => writer.finish().await?,
        };
        sink.flush().await.map_err(OwlCodecError::Io)
    }
}
