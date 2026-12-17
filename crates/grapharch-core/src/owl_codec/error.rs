//! Typed failures of reading or writing an OWL 2 structural syntax.
use {super::super::rdf_codec::OwlSyntax, std::fmt};

/// Why an OWL document could not be read or written.
#[derive(Debug)]
pub enum OwlCodecError {
    /// The input or output failed; not a property of the document.
    Io(std::io::Error),
    /// The document is not valid in its syntax, uses a construct the codec
    /// does not support, or exceeds a codec bound.
    Invalid {
        /// The syntax the document was read or written as.
        syntax:  OwlSyntax,
        /// The codec's description of the first failure.
        message: String,
    },
}

impl OwlCodecError {
    /// Whether the failure is the document's, not the input's.
    pub fn is_document_error(&self) -> bool { !matches!(self, Self::Io(_)) }

    pub(super) fn invalid(syntax: OwlSyntax, error: impl fmt::Display) -> Self {
        Self::Invalid { syntax, message: error.to_string() }
    }
}

impl fmt::Display for OwlCodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "OWL input or output failed: {error}"),
            Self::Invalid { syntax, message } => {
                write!(f, "invalid {syntax}: {message}")
            },
        }
    }
}

impl std::error::Error for OwlCodecError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Invalid { .. } => None,
        }
    }
}
