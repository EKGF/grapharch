//! What publishing an ontology's serializations produced: the files written
//! and, for each format left out, its typed reason.
use {super::DownloadFormat, std::fmt};

/// One published file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// The file name, beside the original.
    pub file:       String,
    /// The serialization, or `None` for the original file itself.
    pub format:     Option<DownloadFormat>,
    /// The media type the file is served with.
    pub media_type: &'static str,
    /// The format's name for a download link.
    pub label:      &'static str,
}

/// Why a format was not published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The source holds named graphs, which the format cannot carry.
    NamedGraphs,
    /// The source is not an OWL 2 ontology document: the reverse mapping
    /// refused statements, or found no ontology header.
    NotOwlMappable {
        /// How many main triples the reverse mapping refused.
        refused: u64,
        /// The first refusal.
        first:   String,
    },
    /// Some OWL constructs have no RDF mapping.
    NotRdfMappable {
        /// How many constructs were left out.
        unmapped: u64,
        /// The first of them.
        first:    String,
    },
    /// The format's writer refused a statement or construct of the source.
    Unwritable {
        /// The writer's description of the failure.
        message: String,
    },
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NamedGraphs => {
                f.write_str(
                    "the source holds named graphs, which it cannot carry",
                )
            },
            Self::NotOwlMappable { refused, first } => {
                write!(
                    f,
                    "the RDF is not an OWL 2 ontology document: the reverse \
                     mapping refused {refused} statements, first: {first}"
                )
            },
            Self::NotRdfMappable { unmapped, first } => {
                write!(
                    f,
                    "{unmapped} OWL constructs have no RDF mapping, first: \
                     {first}"
                )
            },
            Self::Unwritable { message } => {
                write!(f, "its writer refused the source: {message}")
            },
        }
    }
}

/// One format left out, with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The format.
    pub format: DownloadFormat,
    /// Why it was left out.
    pub reason: SkipReason,
}

/// The files published beside one ontology and the formats left out.
/// bounded: at most one entry per [`DownloadFormat`] plus the original.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Downloads {
    /// The original first, then each serialization in
    /// [`DownloadFormat::ALL`] order.
    pub files:   Vec<Download>,
    /// The formats left out.
    pub skipped: Vec<Skipped>,
}
