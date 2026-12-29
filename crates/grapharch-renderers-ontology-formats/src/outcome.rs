//! What publishing an ontology's serializations produced: the files written
//! and, for each format left out, its typed reason.
use {
    super::{DownloadFormat, Refusals},
    grapharch_rdf_io::rdf::SourceSyntax,
    iri_rfc3987::Iri,
    std::fmt,
};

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
    NotOwlMappable(Refusals),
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
            Self::NotOwlMappable(refusals) => {
                write!(
                    f,
                    "the RDF is not an OWL 2 ontology document: {refusals}"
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
    pub files:           Vec<Download>,
    /// The formats left out.
    pub skipped:         Vec<Skipped>,
    /// The annotation properties the OWL 2 formats declare and the original
    /// only uses.
    // bounded: the properties of one collected source.
    pub(crate) declared: Vec<Iri<String>>,
    /// Those of `declared` that no well-known vocabulary has: only the way
    /// the original uses them says that they are annotation properties.
    // bounded: as `declared`.
    pub(crate) guessed: Vec<Iri<String>>,
}

impl Downloads {
    /// Every format left out and why, as one sentence part after "is not
    /// published as"; `None` when nothing is left out.
    pub fn omissions(&self) -> Option<String> {
        // bounded: at most one entry per download format.
        let mut groups: Vec<(&SkipReason, Vec<&str>)> = Vec::new();
        for skipped in &self.skipped {
            let label = skipped.format.label();
            match groups.iter_mut().find(|group| *group.0 == skipped.reason) {
                Some((_, labels)) => labels.push(label),
                None => groups.push((&skipped.reason, vec![label])),
            }
        }
        (!groups.is_empty()).then(|| {
            groups
                .iter()
                .map(|(reason, labels)| {
                    format!("{}: {reason}", labels.join(", "))
                })
                .collect::<Vec<_>>()
                .join("; nor as ")
        })
    }

    /// The added annotation properties that no well-known vocabulary has,
    /// when a file declares them.
    pub fn guessed_declarations(&self) -> Vec<&str> {
        match self.added_declarations() {
            Some(_) => self.guessed.iter().map(Iri::as_str).collect(),
            None => Vec::new(),
        }
    }

    /// The formats that declare annotation properties the original only
    /// uses, and those properties; `None` when there are none.
    pub fn added_declarations(&self) -> Option<(Vec<&str>, Vec<&str>)> {
        let formats = self
            .files
            .iter()
            .filter(|file| {
                file.format.is_some_and(|format| {
                    matches!(format.syntax(), SourceSyntax::Owl(_))
                })
            })
            .map(|file| file.label)
            .collect::<Vec<_>>();
        (!formats.is_empty() && !self.declared.is_empty()).then(|| {
            (
                formats,
                self.declared.iter().map(Iri::as_str).collect(),
            )
        })
    }
}
