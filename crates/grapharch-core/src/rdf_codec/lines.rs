//! N-Quads over blocking streams, for the store transactions and the RDF4J
//! client, which are themselves blocking. Blank nodes keep their labels: the
//! dataset's own statements travel, not a document's.
use {
    super::{RdfCodecError, RdfSyntax, TermBridge},
    iri_rfc3987::Iri,
    oxrdf::Quad,
    rdf_line_codec::{LineEncoder, LineSyntax, RdfVersion},
    std::{
        io::{self, BufRead, Write},
        num::NonZeroUsize,
    },
};

/// The most bytes one line of a transferred dataset may take.
const LINE_BYTES: usize = 64 * 1024 * 1024;

/// The deepest triple-term nesting read, which the dataset then refuses.
const DEPTH: usize = 32;

/// The scope of labels that never leave the dataset.
fn scope() -> io::Result<Iri<String>> {
    Iri::parse_owned("urn:grapharch:dataset".to_owned())
        .map_err(|_| io::Error::other("invalid blank node scope"))
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        RdfCodecError::invalid(RdfSyntax::NQuads, error),
    )
}

/// The statements of an N-Quads stream, one line at a time. The first
/// failure ends the stream.
pub(crate) struct NQuadLines<R> {
    input:  R,
    syntax: LineSyntax,
    // bounded: LINE_BYTES.
    line:   Vec<u8>,
    failed: bool,
}

impl<R: BufRead> NQuadLines<R> {
    pub(crate) fn new(input: R) -> io::Result<Self> {
        Ok(Self {
            input,
            syntax: LineSyntax::new(scope()?, RdfVersion::V12, DEPTH),
            line: Vec::new(),
            failed: false,
        })
    }

    fn read(&mut self) -> io::Result<Option<Quad>> {
        loop {
            self.line.clear();
            let read = io::Read::take(&mut self.input, LINE_BYTES as u64)
                .read_until(b'\n', &mut self.line)?;
            if read == 0 {
                return Ok(None);
            }
            if self.line.last() == Some(&b'\n') {
                self.line.pop();
            } else if read == LINE_BYTES {
                return Err(invalid(format!(
                    "a line exceeds {LINE_BYTES} bytes"
                )));
            }
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            if let Some(quad) =
                self.syntax.parse_nquad(&self.line).map_err(invalid)?
            {
                return TermBridge::labelled_quad(&quad)
                    .map(Some)
                    .map_err(io::Error::other);
            }
        }
    }
}

impl<R: BufRead> Iterator for NQuadLines<R> {
    type Item = io::Result<Quad>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let next = self.read().transpose();
        self.failed = matches!(next, Some(Err(_)));
        next
    }
}

/// Writes dataset statements as N-Quads, one `write_all` for each.
pub(crate) struct NQuadLineWriter<W> {
    output:  W,
    encoder: LineEncoder,
    scope:   Iri<String>,
    // bounded: one encoded statement.
    line:    Vec<u8>,
}

impl<W: Write> NQuadLineWriter<W> {
    pub(crate) fn new(output: W) -> io::Result<Self> {
        let scope = scope()?;
        Ok(Self {
            output,
            encoder: LineEncoder::preserving_blank_node_labels(
                RdfVersion::V12,
                const { NonZeroUsize::new(LINE_BYTES).unwrap() },
                DEPTH,
                scope.clone(),
            ),
            scope,
            line: Vec::new(),
        })
    }

    pub(crate) fn write(&mut self, quad: &Quad) -> io::Result<()> {
        self.line.clear();
        let view =
            TermBridge::view(&self.scope, quad).map_err(io::Error::other)?;
        self.encoder
            .encode_nquad(view, &mut self.line)
            .map_err(invalid)?;
        self.output.write_all(&self.line)
    }

    /// The output, not yet flushed.
    pub(crate) fn into_inner(self) -> W { self.output }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: &str = concat!(
        "<urn:s> <urn:p> _:kept <urn:g> .\n",
        "_:kept <urn:p> \"a\\tb\\n\\\"\\\\ \u{20ac}\" .\n",
        "<urn:s> <urn:p> \"chat\"@fr _:graph .\n",
        "<urn:s> <urn:p> \"1\"^^<http://www.w3.org/2001/XMLSchema#integer> .\n",
    );

    #[test]
    fn statements_travel_unchanged_with_their_blank_labels() -> io::Result<()> {
        let text = format!("# comment\n\n{}", LINES.replace('\n', "\r\n"));
        let mut writer = NQuadLineWriter::new(Vec::new())?;
        for quad in NQuadLines::new(text.as_bytes())? {
            writer.write(&quad?)?;
        }
        assert_eq!(
            String::from_utf8(writer.into_inner()).unwrap(),
            LINES
        );
        Ok(())
    }

    #[test]
    fn the_last_line_may_lack_its_terminator() -> io::Result<()> {
        let quads = NQuadLines::new(LINES.trim_end().as_bytes())?
            .collect::<io::Result<Vec<_>>>()?;
        assert_eq!(quads.len(), 4);
        Ok(())
    }

    #[test]
    fn an_invalid_line_ends_the_stream() -> io::Result<()> {
        let text = "<urn:s> <urn:p> <urn:o> .\n<urn:s> <urn:p> .\n<urn:s> \
                    <urn:p> <urn:o> .\n";
        let mut lines = NQuadLines::new(text.as_bytes())?;
        assert!(lines.next().unwrap().is_ok());
        let error = lines.next().unwrap().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(lines.next().is_none());
        Ok(())
    }
}
