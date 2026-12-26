//! Content sniffing over a bounded document head.
use {
    super::{OwlSyntax, RdfSyntax, json_header::JsonHeader},
    std::path::Path,
    tokio::io::{AsyncRead, AsyncReadExt},
};

/// The first bytes of a document, enough to recognise its syntax.
#[derive(Clone, Debug)]
pub struct Head(Vec<u8>);

const OWL_NAMESPACE: &str = "http://www.w3.org/2002/07/owl#";
const RDF_NAMESPACE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XHTML_NAMESPACE: &str = "http://www.w3.org/1999/xhtml";

impl Head {
    /// How many leading bytes detection inspects.
    pub const BYTES: usize = 8192;

    /// Read at most [`Self::BYTES`] from the start of `input`.
    pub async fn read<R: AsyncRead + Unpin>(
        input: &mut R,
    ) -> std::io::Result<Self> {
        // bounded: at most `BYTES` bytes.
        let mut bytes = Vec::with_capacity(Self::BYTES);
        input
            .take(Self::BYTES as u64)
            .read_to_end(&mut bytes)
            .await?;
        Ok(Self(bytes))
    }

    /// Read the head of a local file.
    pub async fn of_file(path: &Path) -> std::io::Result<Self> {
        let mut file = async_fs_io::AsyncFile::open(path).await?;
        Self::read(&mut file).await
    }

    /// A head over already available bytes, truncated to [`Self::BYTES`].
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(bytes[..bytes.len().min(Self::BYTES)].to_vec())
    }

    /// The head as text, after a byte-order mark and leading whitespace.
    fn text(&self) -> &str {
        let bytes = self.0.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&self.0);
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text,
            // The head may end inside a multi-byte character.
            Err(error) => {
                std::str::from_utf8(&bytes[..error.valid_up_to()])
                    .unwrap_or_default()
            },
        };
        text.trim_start()
    }

    /// The text after the XML prolog: declaration, comments, processing
    /// instructions and the document type declaration.
    fn after_prolog(&self) -> &str {
        let mut text = self.text();
        loop {
            text = text.trim_start();
            let skipped = if text.starts_with("<?") {
                text.find("?>").map(|end| end + 2)
            } else if text.starts_with("<!--") {
                text.find("-->").map(|end| end + 3)
            } else if text.len() >= 9 &&
                text[..9].eq_ignore_ascii_case("<!doctype")
            {
                text.find('>').map(|end| end + 1)
            } else {
                return text
            };
            match skipped {
                Some(end) => text = &text[end..],
                None => return "",
            }
        }
    }

    /// The root element's start tag, when the document is markup.
    fn root_tag(&self) -> Option<&str> {
        let text = self.after_prolog();
        let rest = text.strip_prefix('<')?;
        let end = rest.find('>').unwrap_or(rest.len());
        Some(&rest[..end])
    }

    /// The root element's local name and whether its start tag binds or
    /// uses `namespace`.
    fn root(&self, namespace: &str) -> Option<(&str, bool)> {
        let tag = self.root_tag()?;
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or_default();
        let local = name.rsplit(':').next().unwrap_or(name);
        Some((local, tag.contains(namespace)))
    }

    /// The markup syntax of an XML or HTML document.
    pub(super) fn markup(&self) -> Option<RdfSyntax> {
        let (local, rdf) = self.root(RDF_NAMESPACE)?;
        if local == "RDF" || rdf {
            return Some(RdfSyntax::RdfXml)
        }
        if local.eq_ignore_ascii_case("html") {
            let xml = self.text().starts_with("<?xml") ||
                self.root(XHTML_NAMESPACE).is_some_and(|(_, xhtml)| xhtml);
            return Some(
                if xml {
                    RdfSyntax::XhtmlRdfa
                } else {
                    RdfSyntax::HtmlRdfa
                },
            )
        }
        None
    }

    /// Whether the root element is an OWL/XML `Ontology`.
    fn owl_xml(&self) -> bool {
        self.root(OWL_NAMESPACE)
            .is_some_and(|(local, owl)| local == "Ontology" && owl)
    }

    /// The form of an OWL/JSON document, or `None` for any other document.
    pub(super) fn owl_json(&self) -> Option<OwlSyntax> {
        JsonHeader::of(self.text())?.syntax()
    }

    /// The text syntax a document's first keyword reveals.
    fn keyword(&self) -> Option<SourceSyntax> {
        let text = self.text();
        let mut lines = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        let first = lines.next()?;
        if first.starts_with('{') || first.starts_with('[') {
            if let Some(owl) = self.owl_json() {
                return Some(SourceSyntax::Owl(owl))
            }
            return text
                .contains("\"@context\"")
                .then_some(SourceSyntax::Rdf(RdfSyntax::JsonLd))
        }
        if first.starts_with('<') {
            if self.owl_xml() {
                return Some(SourceSyntax::Owl(OwlSyntax::OwlXml))
            }
            return self.markup().map(SourceSyntax::Rdf)
        }
        let word = first
            .split(|c: char| c.is_whitespace() || c == '(' || c == ':')
            .next()
            .unwrap_or_default();
        let after = first[word.len()..].trim_start();
        match word {
            "Prefix" | "Ontology" | "Import" if after.starts_with('(') => {
                Some(SourceSyntax::Owl(OwlSyntax::Functional))
            },
            "Prefix" | "Ontology" | "Import" | "Class" | "ObjectProperty" |
            "DataProperty" | "AnnotationProperty" | "Individual" |
            "Datatype"
                if after.starts_with(':') =>
            {
                Some(SourceSyntax::Owl(OwlSyntax::Manchester))
            },
            "@prefix" | "@base" => Some(SourceSyntax::Rdf(RdfSyntax::Turtle)),
            _ if word.eq_ignore_ascii_case("PREFIX") ||
                word.eq_ignore_ascii_case("BASE") =>
            {
                Some(SourceSyntax::Rdf(
                    if text.contains('{') {
                        RdfSyntax::TriG
                    } else {
                        RdfSyntax::Turtle
                    },
                ))
            },
            _ => None,
        }
    }
}

/// The syntax of one source document: RDF or an OWL 2 structural syntax.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SourceSyntax {
    /// An RDF serialization.
    Rdf(RdfSyntax),
    /// An OWL 2 structural syntax.
    Owl(OwlSyntax),
}

impl SourceSyntax {
    /// Detect a document's syntax from its extension, confirmed or
    /// corrected by its first bytes. `.owl` and `.xml` documents hold
    /// RDF/XML or OWL/XML; `.owl` may also hold a text syntax. `.json`
    /// is JSON-LD only with an `@context`, or OWL/JSON with its header.
    pub fn detect(path: &Path, head: &Head) -> Option<Self> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("owl" | "xml") => {
                if head.owl_xml() {
                    return Some(Self::Owl(OwlSyntax::OwlXml))
                }
                head.markup().map(Self::Rdf).or_else(|| head.keyword())
            },
            Some("json") => {
                // JSON opens with a brace or bracket, so a keyword of a JSON
                // document names a JSON syntax.
                head.keyword().filter(|syntax| {
                    matches!(
                        syntax,
                        Self::Rdf(RdfSyntax::JsonLd) |
                            Self::Owl(
                                OwlSyntax::OwlJson | OwlSyntax::OwlJsonLines
                            )
                    )
                })
            },
            Some(extension) => {
                if let Some(owl) = OwlSyntax::from_extension(extension) {
                    return Some(Self::Owl(owl.sniffed(head)))
                }
                match RdfSyntax::from_extension(extension) {
                    Some(rdf) => Some(Self::Rdf(rdf.sniffed(head))),
                    None => head.keyword(),
                }
            },
            None => head.keyword(),
        }
    }

    /// The syntax's media type.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Rdf(syntax) => syntax.media_type(),
            Self::Owl(syntax) => syntax.media_type(),
        }
    }

    /// The syntax's human name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rdf(syntax) => syntax.name(),
            Self::Owl(syntax) => syntax.name(),
        }
    }
}

impl std::fmt::Display for SourceSyntax {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
