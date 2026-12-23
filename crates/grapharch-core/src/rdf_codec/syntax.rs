//! The RDF syntaxes GraphArch reads and writes through the Legra codecs, and
//! their detection from a file extension, a media type and the document's
//! first bytes.
use {
    super::sniff::Head,
    owl_json_codec::DocumentForm,
    std::{fmt, path::Path},
};

/// One concrete RDF serialization.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum RdfSyntax {
    /// N-Triples (`rdf-line-codec`).
    NTriples,
    /// N-Quads (`rdf-line-codec`).
    NQuads,
    /// Turtle (`rdf-turtle-codec`).
    Turtle,
    /// TriG (`rdf-turtle-codec`).
    TriG,
    /// RDF/XML (`rdf-xml-codec`).
    RdfXml,
    /// JSON-LD (`rdf-jsonld-codec`).
    JsonLd,
    /// HTML+RDFa (`rdf-rdfa-codec`).
    HtmlRdfa,
    /// XHTML+RDFa (`rdf-rdfa-codec`).
    XhtmlRdfa,
    /// Notation3, which no Legra codec reads; Oxigraph's N3 parser reads it.
    N3,
}

impl RdfSyntax {
    /// Every syntax, in a stable order.
    pub const ALL: [Self; 9] = [
        Self::NTriples,
        Self::NQuads,
        Self::Turtle,
        Self::TriG,
        Self::RdfXml,
        Self::JsonLd,
        Self::HtmlRdfa,
        Self::XhtmlRdfa,
        Self::N3,
    ];

    /// The human name of the syntax.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NTriples => "N-Triples",
            Self::NQuads => "N-Quads",
            Self::Turtle => "Turtle",
            Self::TriG => "TriG",
            Self::RdfXml => "RDF/XML",
            Self::JsonLd => "JSON-LD",
            Self::HtmlRdfa => "HTML+RDFa",
            Self::XhtmlRdfa => "XHTML+RDFa",
            Self::N3 => "N3",
        }
    }

    /// The registered media type of the syntax.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::NTriples => "application/n-triples",
            Self::NQuads => "application/n-quads",
            Self::Turtle => "text/turtle",
            Self::TriG => "application/trig",
            Self::RdfXml => "application/rdf+xml",
            Self::JsonLd => "application/ld+json",
            Self::HtmlRdfa => "text/html",
            Self::XhtmlRdfa => "application/xhtml+xml",
            Self::N3 => "text/n3",
        }
    }

    /// The canonical file extension of the syntax.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::NTriples => "nt",
            Self::NQuads => "nq",
            Self::Turtle => "ttl",
            Self::TriG => "trig",
            Self::RdfXml => "rdf",
            Self::JsonLd => "jsonld",
            Self::HtmlRdfa => "html",
            Self::XhtmlRdfa => "xhtml",
            Self::N3 => "n3",
        }
    }

    /// Whether the syntax carries named graphs.
    pub const fn holds_datasets(self) -> bool {
        matches!(self, Self::NQuads | Self::TriG | Self::JsonLd)
    }

    /// Whether [`RdfWriter::rdf11`] writes documents of the syntax: every
    /// syntax but the HTML pages that carry RDFa.
    ///
    /// [`RdfWriter::rdf11`]: super::RdfWriter::rdf11
    pub const fn serializable(self) -> bool {
        !matches!(self, Self::HtmlRdfa | Self::XhtmlRdfa)
    }

    /// Whether source discovery collects documents of the syntax. HTML pages
    /// are read for RDFa only when configured as RDF sources.
    pub const fn discoverable(self) -> bool {
        !matches!(self, Self::HtmlRdfa | Self::XhtmlRdfa)
    }

    /// Whether a path names a document source discovery collects as RDF.
    pub fn discovered(path: &Path) -> bool {
        Self::from_path(path).is_some_and(Self::discoverable)
    }

    /// Whether a Legra codec reads the syntax.
    pub const fn read_by_legra_codec(self) -> bool { !matches!(self, Self::N3) }

    /// The syntax a file extension names unambiguously. `.owl` and `.xml`
    /// may hold RDF/XML or OWL/XML; [`SourceSyntax::detect`] sniffs them.
    ///
    /// [`SourceSyntax::detect`]: super::SourceSyntax::detect
    pub fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "nt" | "ntriples" => Self::NTriples,
            "nq" | "nquads" => Self::NQuads,
            "ttl" | "turtle" => Self::Turtle,
            "trig" => Self::TriG,
            "rdf" | "rdfxml" => Self::RdfXml,
            "jsonld" => Self::JsonLd,
            "html" | "htm" => Self::HtmlRdfa,
            "xhtml" => Self::XhtmlRdfa,
            "n3" => Self::N3,
            _ => return None,
        })
    }

    /// The syntax a media type names, ignoring parameters.
    pub fn from_media_type(media_type: &str) -> Option<Self> {
        let essence = media_type
            .split(';')
            .next()
            .unwrap_or(media_type)
            .trim()
            .to_ascii_lowercase();
        Some(match essence.as_str() {
            "application/n-triples" => Self::NTriples,
            "application/n-quads" => Self::NQuads,
            "text/turtle" | "application/x-turtle" => Self::Turtle,
            "application/trig" | "application/x-trig" => Self::TriG,
            "application/rdf+xml" => Self::RdfXml,
            "application/ld+json" => Self::JsonLd,
            "text/html" => Self::HtmlRdfa,
            "application/xhtml+xml" => Self::XhtmlRdfa,
            "text/n3" => Self::N3,
            _ => return None,
        })
    }

    /// The syntax of a path's extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|value| value.to_str())
            .and_then(Self::from_extension)
    }

    /// Confirm or correct an extension-derived syntax from the document's
    /// first bytes. Text syntaxes without a reliable signature keep the
    /// extension's answer.
    pub(super) fn sniffed(self, head: &Head) -> Self {
        match self {
            Self::RdfXml | Self::XhtmlRdfa | Self::HtmlRdfa => {
                head.markup().unwrap_or(self)
            },
            _ => self,
        }
    }
}

impl fmt::Display for RdfSyntax {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One OWL 2 structural syntax.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum OwlSyntax {
    /// OWL 2 Functional-Style Syntax (`owl-functional-codec`).
    Functional,
    /// OWL 2 Manchester Syntax (`owl-manchester-codec`).
    Manchester,
    /// OWL 2 XML Serialization (`owl-xml-codec`).
    OwlXml,
    /// OWL/JSON in its pretty form, one JSON text (`owl-json-codec`).
    OwlJson,
    /// OWL/JSON in its line form, one axiom per line (`owl-json-codec`).
    OwlJsonLines,
}

impl OwlSyntax {
    /// Every OWL syntax, in a stable order.
    pub const ALL: [Self; 5] = [
        Self::Functional,
        Self::Manchester,
        Self::OwlXml,
        Self::OwlJson,
        Self::OwlJsonLines,
    ];

    /// The human name of the syntax.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Functional => "OWL Functional Syntax",
            Self::Manchester => "OWL Manchester Syntax",
            Self::OwlXml => "OWL/XML",
            Self::OwlJson => "OWL/JSON",
            Self::OwlJsonLines => "OWL/JSON Lines",
        }
    }

    /// The media type of the syntax.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Functional => "text/owl-functional",
            Self::Manchester => "text/owl-manchester",
            Self::OwlXml => "application/owl+xml",
            Self::OwlJson => DocumentForm::Pretty.media_type(),
            Self::OwlJsonLines => DocumentForm::Lines.media_type(),
        }
    }

    /// The canonical file extension of the syntax.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Functional => "ofn",
            Self::Manchester => "omn",
            Self::OwlXml => "owx",
            Self::OwlJson => DocumentForm::Pretty.file_extension(),
            Self::OwlJsonLines => DocumentForm::Lines.file_extension(),
        }
    }

    /// The OWL syntax a file extension names unambiguously.
    pub fn from_extension(extension: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|syntax| syntax.extension().eq_ignore_ascii_case(extension))
    }

    /// Whether a path may name an OWL document source discovery collects:
    /// `.ofn`, `.omn`, `.owx`, `.owj` and `.owjl`, and `.owl`, which holds
    /// RDF/XML or an OWL structural syntax that [`SourceSyntax::detect`] tells
    /// apart.
    ///
    /// [`SourceSyntax::detect`]: super::SourceSyntax::detect
    pub fn discovered(path: &Path) -> bool {
        path.extension()
            .and_then(|value| value.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("owl") ||
                    Self::from_extension(extension).is_some()
            })
    }

    /// Correct an extension-derived syntax from the document's first bytes.
    /// The extension of an OWL/JSON file does not decide its form: the first
    /// JSON value does.
    pub(super) fn sniffed(self, head: &Head) -> Self {
        match self {
            Self::OwlJson | Self::OwlJsonLines => {
                head.owl_json().unwrap_or(self)
            },
            _ => self,
        }
    }

    /// The OWL syntax a media type names, ignoring parameters.
    pub fn from_media_type(media_type: &str) -> Option<Self> {
        let essence = media_type
            .split(';')
            .next()
            .unwrap_or(media_type)
            .trim()
            .to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|syntax| syntax.media_type() == essence)
    }
}

impl fmt::Display for OwlSyntax {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
