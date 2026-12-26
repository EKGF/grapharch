//! Typed failures of reading or writing RDF through the codecs.
use {super::RdfSyntax, std::fmt};

/// Why a document could not be read or written.
#[derive(Debug)]
pub enum RdfCodecError {
    /// The input or output failed; not a property of the document.
    Io(std::io::Error),
    /// The document is not valid in its syntax, or exceeds a codec bound.
    Invalid {
        /// The syntax the document was read as.
        syntax:  RdfSyntax,
        /// The codec's description of the first failure.
        message: String,
    },
    /// A valid statement the shared dataset cannot hold, such as an RDF 1.2
    /// triple term.
    Unrepresentable(&'static str),
}

impl RdfCodecError {
    /// Whether the failure is the document's, not the input's: content
    /// documents with such a failure are reported and skipped.
    pub fn is_document_error(&self) -> bool { !matches!(self, Self::Io(_)) }

    pub(super) fn invalid(syntax: RdfSyntax, error: impl fmt::Display) -> Self {
        Self::Invalid { syntax, message: error.to_string() }
    }
}

impl fmt::Display for RdfCodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "RDF input or output failed: {error}"),
            Self::Invalid { syntax, message } => {
                write!(f, "invalid {syntax}: {message}")
            },
            Self::Unrepresentable(what) => {
                write!(
                    f,
                    "{what} cannot be held in the GraphArch dataset"
                )
            },
        }
    }
}

impl std::error::Error for RdfCodecError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for RdfCodecError {
    fn from(error: std::io::Error) -> Self { Self::Io(error) }
}
