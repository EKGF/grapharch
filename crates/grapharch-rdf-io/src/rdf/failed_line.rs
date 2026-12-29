//! The line at which a document stops being valid.
use {
    super::{QuadReader, RdfCodecError, RdfSyntax, ReadBounds},
    std::{
        pin::Pin,
        sync::atomic::{AtomicUsize, Ordering},
        task::{Context, Poll, ready},
    },
    tokio::io::{AsyncBufRead, AsyncRead, ReadBuf},
};

/// Finds the line of a document error, which the codecs do not state.
pub struct FailedLine;

impl FailedLine {
    /// The line of `input`, counted from one, that a parser has reached when
    /// it rejects the document. The error is at that line or before it.
    pub async fn of(
        input: impl AsyncBufRead + Unpin,
        syntax: RdfSyntax,
        base: &str,
        bounds: ReadBounds,
    ) -> Result<usize, RdfCodecError> {
        let lines = AtomicUsize::new(0);
        let mut reader = QuadReader::new(
            LineByLine::new(input, &lines),
            syntax,
            base,
            bounds,
        )?;
        loop {
            match reader.next_quad().await {
                Ok(Some(_)) => {},
                Err(error) if !error.is_document_error() => return Err(error),
                Ok(None) | Err(_) => break,
            }
        }
        drop(reader);
        Ok(lines.into_inner().max(1))
    }
}

/// Hands out one line at a time, so that what a parser has read when it stops
/// ends at the line it could not read.
pub(super) struct LineByLine<'a, R> {
    input:  R,
    /// The lines handed out, completely or in part.
    lines:  &'a AtomicUsize,
    /// A part of the last line was handed out.
    within: bool,
}

impl<'a, R> LineByLine<'a, R> {
    pub(super) fn new(input: R, lines: &'a AtomicUsize) -> Self {
        Self { input, lines, within: false }
    }
}

impl<R: AsyncBufRead + Unpin> AsyncRead for LineByLine<'_, R> {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let held = ready!(Pin::new(&mut this.input).poll_fill_buf(context))?;
        let line = held
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(held.len(), |end| end + 1);
        let now = &held[..line.min(buffer.remaining())];
        if !now.is_empty() {
            if !this.within {
                this.lines.fetch_add(1, Ordering::Relaxed);
            }
            this.within = !now.ends_with(b"\n");
        }
        buffer.put_slice(now);
        let read = now.len();
        Pin::new(&mut this.input).consume(read);
        Poll::Ready(Ok(()))
    }
}
