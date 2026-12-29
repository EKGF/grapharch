//! Manchester Syntax with composed class expressions and data ranges.
use {
    super::{OwlCodecError, OwlEvent, OwlReadBounds},
    crate::rdf::OwlSyntax,
    iri_rfc3987::Iri,
    owl_manchester_codec::{
        Deviation,
        DocumentLimits,
        Limits,
        ManchesterReader,
        NameRole,
        ParseError,
        ReadError,
        ReadFailure,
    },
    owl_structural_model::DeclarationFacts,
    std::{
        num::NonZeroUsize,
        sync::mpsc::{Receiver, channel},
    },
    tokio::io::AsyncRead,
};

/// The object and data properties that an OWL document declares, from a first
/// pass over it.
///
/// In Manchester Syntax, `hasPart some X` does not say whether `hasPart` links
/// objects or gives data, and its declaration can come later in the document.
/// The other syntaxes say it where the property is used.
#[derive(Clone, Default)]
pub struct DeclaredProperties(DeclarationFacts);

impl DeclaredProperties {
    /// The most bytes that the properties of one document take in memory,
    /// enough for about 200,000 of them.
    const HELD_BYTES: NonZeroUsize = NonZeroUsize::new(64 << 20).unwrap();

    /// Read the declarations of the whole document `input`. A document in a
    /// syntax that needs none is not read.
    pub async fn read<R: AsyncRead + Unpin>(
        input: R,
        syntax: OwlSyntax,
        bounds: OwlReadBounds,
    ) -> Result<Self, OwlCodecError> {
        if syntax != OwlSyntax::Manchester {
            return Ok(Self::default());
        }
        ManchesterReader::new(input, bounds.manchester())
            .with_owl_api_forms(|_| {})
            .declared_properties(Self::HELD_BYTES)
            .await
            .map(Self)
            .map_err(OwlCodecError::manchester)
    }
}

impl OwlReadBounds {
    fn manchester(self) -> DocumentLimits {
        DocumentLimits {
            token_bytes: self.item_bytes,
            prefixes:    self.prefixes.get(),
        }
    }
}

impl OwlCodecError {
    fn manchester(failure: ReadFailure) -> Self {
        match failure.error {
            ReadError::Io(error) => Self::Io(error),
            ReadError::UnresolvedPropertyRole { .. } |
            ReadError::ClassExpression {
                error:
                    ParseError::UnresolvedProperty { .. } |
                    ParseError::Unresolved {
                        role: NameRole::ObjectProperty | NameRole::DataProperty,
                        ..
                    },
                ..
            } => {
                Self::invalid(
                    OwlSyntax::Manchester,
                    format!(
                        "{failure}: this file does not declare the property \
                         as an object or data property; declare it here, also \
                         when an imported ontology declares it"
                    ),
                )
            },
            _ => Self::invalid(OwlSyntax::Manchester, failure),
        }
    }
}

/// Reads one Manchester document as [`OwlEvent`]s, also with the forms that
/// only the OWL API writes, and so Protégé and ROBOT.
pub(super) struct ManchesterDocument<R> {
    reader:     ManchesterReader<R>,
    // bounded: `next_event` empties it at each event.
    deviations: Receiver<Deviation>,
}

impl<R: AsyncRead + Unpin + Send> ManchesterDocument<R> {
    pub(super) fn new(
        input: R,
        scope: Iri<String>,
        bounds: OwlReadBounds,
        declared: DeclaredProperties,
    ) -> Self {
        let expressions = Limits {
            input_bytes: bounds.item_bytes,
            iri_bytes:   bounds.item_bytes,
            depth:       Limits::MAX_DEPTH,
        };
        let (found, deviations) = channel();
        let reader = ManchesterReader::new(input, bounds.manchester())
            .with_declared_properties(expressions, Some(scope), declared.0)
            .with_owl_api_forms(move |deviation| {
                // Fails only once the document that reads it is gone.
                let _ = found.send(deviation);
            });
        Self { reader, deviations }
    }

    /// The forms outside the W3C grammar found since the last call.
    pub(super) fn deviations(&mut self) -> Vec<Deviation> {
        self.deviations.try_iter().collect()
    }

    /// The next event, or `None` once the whole document was accepted.
    pub(super) async fn next_event(
        &mut self,
    ) -> Result<Option<OwlEvent>, OwlCodecError> {
        match self.reader.next_event().await {
            Ok(Some(event)) => Ok(OwlEvent::manchester(event)),
            Ok(None) => {
                Err(OwlCodecError::invalid(
                    OwlSyntax::Manchester,
                    "the document ended before its last frame closed",
                ))
            },
            Err(failure) => Err(OwlCodecError::manchester(failure)),
        }
    }
}
