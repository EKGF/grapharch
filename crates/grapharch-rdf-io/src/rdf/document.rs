//! One whole RDF document held in memory, such as a shipped vocabulary or a
//! small configuration file.
use {
    super::{QuadReader, RdfCodecError, RdfSyntax, ReadBounds},
    oxigraph::store::{StorageError, Store},
    oxrdf::Quad,
    std::num::NonZeroUsize,
};

/// An in-memory RDF document and the base IRI its relative IRIs resolve
/// against, which also scopes its blank nodes: documents read under
/// different bases never share a blank node.
#[derive(Clone, Copy, Debug)]
pub struct RdfDocument<'a> {
    bytes:  &'a [u8],
    syntax: RdfSyntax,
    base:   &'a str,
}

impl<'a> RdfDocument<'a> {
    pub fn new(bytes: &'a [u8], syntax: RdfSyntax, base: &'a str) -> Self {
        Self { bytes, syntax, base }
    }

    /// A Turtle document.
    pub fn turtle(text: &'a str, base: &'a str) -> Self {
        Self::new(text.as_bytes(), RdfSyntax::Turtle, base)
    }

    /// Read the document one statement at a time.
    pub fn reader(self) -> Result<QuadReader<&'a [u8]>, RdfCodecError> {
        let bytes =
            NonZeroUsize::new(self.bytes.len()).unwrap_or(NonZeroUsize::MIN);
        let bounds = ReadBounds::for_document(bytes);
        QuadReader::new(self.bytes, self.syntax, self.base, ReadBounds {
            // A resolved IRI joins the base, or a declared namespace, and a
            // name of the document.
            item_bytes: bytes
                .saturating_mul(NonZeroUsize::new(2).unwrap())
                .saturating_add(self.base.len()),
            ..bounds
        })
    }

    /// Every statement, in document order.
    pub async fn quads(self) -> Result<Vec<Quad>, RdfCodecError> {
        let mut reader = self.reader()?;
        // bounded: the statements of a document already in memory.
        let mut quads = Vec::new();
        while let Some(quad) = reader.next_quad().await? {
            quads.push(quad);
        }
        Ok(quads)
    }

    /// Add every statement to an embedded store in one transaction; an
    /// invalid document adds none.
    pub async fn load(self, store: &Store) -> Result<(), RdfCodecError> {
        let quads = self.quads().await?;
        store.extend(quads).map_err(|error| {
            match error {
                StorageError::Io(error) => RdfCodecError::Io(error),
                error => RdfCodecError::Io(std::io::Error::other(error)),
            }
        })
    }
}
