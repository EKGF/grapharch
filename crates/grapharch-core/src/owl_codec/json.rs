//! OWL/JSON through `owl-json-codec`, as the events of the other syntaxes.
use {
    super::{OwlCodecError, OwlEvent, OwlReadBounds, writer::PREDECLARED},
    crate::rdf_codec::OwlSyntax,
    iri_rfc3987::Iri,
    owl_json_codec::{
        DocumentForm,
        Header,
        Limits,
        OwlJsonReader,
        OwlJsonWriter,
        Prefixes,
        ReadError,
        ReadOptions,
        WriteError,
    },
    std::collections::VecDeque,
    tokio::io::{AsyncRead, AsyncWrite},
};

/// The imports and ontology annotations one written header may state. The
/// format holds them in its first line, so they are collected before it.
const HEADER_ITEMS: usize = 1 << 16;

/// Reads either form of OWL/JSON. A document with named graphs is refused:
/// an ontology's graphs are not merged without being asked to.
pub(super) struct JsonReader<R> {
    reader: OwlJsonReader<R>,
    syntax: OwlSyntax,
    /// The header's events not yet handed out, once it is read.
    /// bounded: the members of one header, limited by `Limits::line_bytes`.
    header: Option<VecDeque<OwlEvent>>,
}

impl<R: AsyncRead + Unpin> JsonReader<R> {
    /// Read `input`, whose anonymous individuals are scoped to `scope`.
    pub(super) fn new(
        input: R,
        syntax: OwlSyntax,
        scope: Iri<String>,
        bounds: OwlReadBounds,
    ) -> Self {
        let limits = Limits {
            prefixes: bounds.prefixes.get(),
            ..Limits::default()
        };
        Self {
            reader: OwlJsonReader::new(
                input,
                scope,
                ReadOptions::default().with_limits(limits),
            ),
            syntax,
            header: None,
        }
    }

    pub(super) async fn next_event(
        &mut self,
    ) -> Result<Option<OwlEvent>, OwlCodecError> {
        let syntax = self.syntax;
        let refused = |error| Self::refused(syntax, error);
        if self.header.is_none() {
            let header = self.reader.header().await.map_err(refused)?;
            self.header = Some(Self::events(header, syntax)?);
        }
        if let Some(event) = self.header.as_mut().and_then(VecDeque::pop_front)
        {
            return Ok(Some(event))
        }
        let entry = self.reader.next_axiom().await.map_err(refused)?;
        Ok(entry.map(|entry| OwlEvent::Axiom(Box::new(entry.into_axiom()))))
    }

    fn events(
        header: &Header,
        syntax: OwlSyntax,
    ) -> Result<VecDeque<OwlEvent>, OwlCodecError> {
        let mut events = VecDeque::new();
        for (name, namespace) in header.prefixes().declared() {
            events.push_back(OwlEvent::Prefix {
                name:      name.to_owned(),
                namespace: Iri::parse_owned(namespace.to_owned()).map_err(
                    |(error, _)| OwlCodecError::invalid(syntax, error),
                )?,
            });
        }
        events.push_back(OwlEvent::Ontology(header.ontology_id().clone()));
        events.extend(header.imports().iter().cloned().map(OwlEvent::Import));
        events.extend(
            header
                .annotations()
                .iter()
                .cloned()
                .map(Box::new)
                .map(OwlEvent::OntologyAnnotation),
        );
        Ok(events)
    }

    fn refused(syntax: OwlSyntax, error: ReadError) -> OwlCodecError {
        match error {
            ReadError::Io(error) => OwlCodecError::Io(error),
            error => OwlCodecError::invalid(syntax, error),
        }
    }
}

/// The header of a document being written, while its members arrive.
#[derive(Default)]
struct Draft {
    header:   Header,
    prefixes: Prefixes,
    /// The imports and ontology annotations so far.
    items:    usize,
}

impl Draft {
    /// Add one event that precedes the axioms.
    fn add(
        mut self,
        event: OwlEvent,
        syntax: OwlSyntax,
    ) -> Result<Self, OwlCodecError> {
        if matches!(
            event,
            OwlEvent::Import(_) | OwlEvent::OntologyAnnotation(_)
        ) {
            self.items += 1;
            if self.items > HEADER_ITEMS {
                return Err(OwlCodecError::invalid(
                    syntax,
                    format!(
                        "more than {HEADER_ITEMS} imports and ontology \
                         annotations"
                    ),
                ));
            }
        }
        self.header = match event {
            OwlEvent::Prefix { name, .. }
                if PREDECLARED.contains(&name.as_str()) =>
            {
                self.header
            },
            OwlEvent::Prefix { name, namespace } => {
                self.prefixes
                    .declare(&name, namespace)
                    .map_err(|error| OwlCodecError::invalid(syntax, error))?;
                self.header
            },
            OwlEvent::Ontology(id) => self.header.with_ontology_id(id),
            OwlEvent::Import(import) => self.header.with_import(import),
            OwlEvent::OntologyAnnotation(annotation) => {
                self.header.with_annotation(*annotation)
            },
            OwlEvent::Axiom(_) => {
                return Err(OwlCodecError::invalid(
                    syntax,
                    "an axiom cannot be part of the header",
                ));
            },
        };
        Ok(self)
    }

    fn header(self) -> Header { self.header.with_prefixes(self.prefixes) }
}

/// Writes one form of OWL/JSON.
pub(super) struct JsonWriter<W> {
    writer: OwlJsonWriter<W>,
    syntax: OwlSyntax,
    /// The header, until the first axiom or the end writes it.
    draft:  Option<Box<Draft>>,
}

impl<W: AsyncWrite + Unpin> JsonWriter<W> {
    /// Write the pretty form to `sink`, or the line form for
    /// [`OwlSyntax::OwlJsonLines`].
    pub(super) fn new(sink: W, syntax: OwlSyntax) -> Self {
        let form = match syntax {
            OwlSyntax::OwlJsonLines => DocumentForm::Lines,
            _ => DocumentForm::Pretty,
        };
        Self {
            writer: OwlJsonWriter::new(sink, form),
            syntax,
            draft: Some(Box::default()),
        }
    }

    pub(super) async fn write(
        &mut self,
        event: OwlEvent,
    ) -> Result<(), OwlCodecError> {
        if let OwlEvent::Axiom(axiom) = event {
            self.end_header().await?;
            let written = self.writer.write_axiom(&axiom).await;
            return written.map_err(|error| Self::refused(self.syntax, error))
        }
        let draft = self.draft.take().ok_or_else(|| {
            OwlCodecError::invalid(
                self.syntax,
                "a prefix, import or ontology annotation follows an axiom",
            )
        })?;
        self.draft = Some(Box::new(draft.add(event, self.syntax)?));
        Ok(())
    }

    /// Write the header, once.
    async fn end_header(&mut self) -> Result<(), OwlCodecError> {
        if let Some(draft) = self.draft.take() {
            let written = self.writer.write_header(&draft.header()).await;
            written.map_err(|error| Self::refused(self.syntax, error))?;
        }
        Ok(())
    }

    /// End the document and return the sink.
    pub(super) async fn finish(mut self) -> Result<W, OwlCodecError> {
        self.end_header().await?;
        let finished = self.writer.finish().await;
        finished.map_err(|error| Self::refused(self.syntax, error))
    }

    fn refused(syntax: OwlSyntax, error: WriteError) -> OwlCodecError {
        match error {
            WriteError::Io(error) => OwlCodecError::Io(error),
            error => OwlCodecError::invalid(syntax, error),
        }
    }
}
