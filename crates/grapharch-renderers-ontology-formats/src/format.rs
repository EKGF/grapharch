//! The serializations published beside an ontology's original file.
use grapharch_core::rdf_codec::{OwlSyntax, RdfSyntax, SourceSyntax};

/// One serialization an ontology is published in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DownloadFormat {
    /// Turtle, `.ttl`.
    Turtle,
    /// RDF/XML under the `.owl` extension ontology tools expect.
    OwlRdfXml,
    /// RDF/XML, `.rdf`.
    RdfXml,
    /// N-Triples, `.nt`.
    NTriples,
    /// N-Quads, `.nq`, for an ontology whose source holds named graphs.
    NQuads,
    /// JSON-LD, `.jsonld`.
    JsonLd,
    /// OWL 2 Functional-Style Syntax, `.ofn`.
    Functional,
    /// OWL 2 Manchester Syntax, `.omn`.
    Manchester,
    /// OWL 2 XML Serialization, `.owx`.
    OwlXml,
    /// OWL/JSON, one JSON text, `.owj`.
    OwlJson,
    /// OWL/JSON, one axiom per line, `.owjl`.
    OwlJsonLines,
}

impl DownloadFormat {
    /// Every format, in the order the downloads are listed.
    pub const ALL: [Self; 11] = [
        Self::Turtle,
        Self::OwlRdfXml,
        Self::RdfXml,
        Self::NTriples,
        Self::NQuads,
        Self::JsonLd,
        Self::Functional,
        Self::Manchester,
        Self::OwlXml,
        Self::OwlJson,
        Self::OwlJsonLines,
    ];

    /// The syntax the format writes.
    pub fn syntax(self) -> SourceSyntax {
        match self {
            Self::Turtle => SourceSyntax::Rdf(RdfSyntax::Turtle),
            Self::OwlRdfXml | Self::RdfXml => {
                SourceSyntax::Rdf(RdfSyntax::RdfXml)
            },
            Self::NTriples => SourceSyntax::Rdf(RdfSyntax::NTriples),
            Self::NQuads => SourceSyntax::Rdf(RdfSyntax::NQuads),
            Self::JsonLd => SourceSyntax::Rdf(RdfSyntax::JsonLd),
            Self::Functional => SourceSyntax::Owl(OwlSyntax::Functional),
            Self::Manchester => SourceSyntax::Owl(OwlSyntax::Manchester),
            Self::OwlXml => SourceSyntax::Owl(OwlSyntax::OwlXml),
            Self::OwlJson => SourceSyntax::Owl(OwlSyntax::OwlJson),
            Self::OwlJsonLines => SourceSyntax::Owl(OwlSyntax::OwlJsonLines),
        }
    }

    /// The file extension, without its dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::OwlRdfXml => "owl",
            _ => {
                match self.syntax() {
                    SourceSyntax::Rdf(syntax) => syntax.extension(),
                    SourceSyntax::Owl(syntax) => syntax.extension(),
                }
            },
        }
    }

    /// The media type a server sends the file with.
    pub fn media_type(self) -> &'static str { self.syntax().media_type() }

    /// The format's name, as a download link labels it.
    pub fn label(self) -> &'static str {
        match self {
            Self::OwlRdfXml => "RDF/XML (.owl)",
            _ => self.syntax().name(),
        }
    }
}
