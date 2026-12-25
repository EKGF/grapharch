//! A collected source's exact text, retained in the knowledge graph so a
//! renderer can publish it byte for byte without rereading the source.
use {
    crate::source::{FileInput, MAX_RDF_BYTES},
    anyhow::{Result, ensure},
    grapharch_core::{rdf_target::SourceText, writer::ContributionStream},
    sha2::{Digest, Sha256},
};

/// The text of one file source, checked against the digest its collection
/// observed.
pub struct RetainedText<'a> {
    input:  &'a FileInput,
    digest: &'a str,
}

impl<'a> RetainedText<'a> {
    /// The text of `input`, whose bytes collection hashed to the hex SHA-256
    /// `digest`.
    pub fn new(input: &'a FileInput, digest: &'a str) -> Self {
        Self { input, digest }
    }

    /// Write the text with its media type and base IRI. A content file
    /// that is not UTF-8 text is not retained; any other source must be.
    pub async fn write(
        &self,
        stream: &mut ContributionStream,
        media_type: &str,
        base: &str,
        content: bool,
    ) -> Result<()> {
        let bytes = async_fs_io::read_bounded(
            self.input.path(),
            MAX_RDF_BYTES as usize,
        )
        .await?;
        ensure!(
            bytes.len() as u64 <= MAX_RDF_BYTES &&
                hex::encode(Sha256::digest(&bytes)) == self.digest,
            "{} changed during collection",
            self.input.source()
        );
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) if content => return Ok(()),
            Err(_) => anyhow::bail!("a published source must be UTF-8 text"),
        };
        let processor = oxrdf::NamedNode::new(self.input.collector.as_str())?;
        for quad in SourceText::new(text, media_type, base)?.quads(&processor) {
            stream.write(quad).await?;
        }
        Ok(())
    }
}
