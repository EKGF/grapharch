//! The line at which a document stops being valid.
use {
    super::{QuadReader, RdfCodecError, RdfSyntax, ReadBounds},
    oxrdf::Quad,
    std::{
        future::poll_fn,
        pin::{Pin, pin},
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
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
        let lines = LinesRead::default();
        let mut reader =
            QuadReader::new(lines.of(input), syntax, base, bounds)?;
        loop {
            match lines.next_quad(&mut reader).await {
                Ok(Some(_)) => {},
                Err(error) if !error.is_document_error() => return Err(error),
                Ok(None) | Err(_) => break,
            }
        }
        drop(reader);
        Ok(lines.count().max(1))
    }
}

/// How far a parser has read. A parser takes all input that is ready before
/// it looks at it, so it gets a line only when it cannot go on without one.
#[derive(Debug, Default)]
pub(super) struct LinesRead {
    /// The lines handed out, completely or in part.
    count:  AtomicUsize,
    /// The parser may have the next line.
    given:  AtomicBool,
    /// The parser asked for a line that it was not given.
    wanted: AtomicBool,
}

impl LinesRead {
    /// `input`, whose lines are counted here.
    pub(super) fn of<R>(&self, input: R) -> LineByLine<'_, R> {
        LineByLine { input, lines: self, within: false }
    }

    pub(super) fn count(&self) -> usize { self.count.load(Ordering::Relaxed) }

    /// The next statement of `reader`, with no line read that it does not
    /// need.
    pub(super) async fn next_quad<R: AsyncBufRead + Unpin>(
        &self,
        reader: &mut QuadReader<LineByLine<'_, R>>,
    ) -> Result<Option<Quad>, RdfCodecError> {
        let mut next = pin!(reader.next_quad());
        poll_fn(|context| {
            loop {
                let polled = next.as_mut().poll(context);
                if polled.is_ready() ||
                    !self.wanted.swap(false, Ordering::Relaxed)
                {
                    return polled;
                }
                self.given.store(true, Ordering::Relaxed);
            }
        })
        .await
    }
}

/// Hands out one line each time that [`LinesRead::next_quad`] allows it.
pub(super) struct LineByLine<'a, R> {
    input:  R,
    lines:  &'a LinesRead,
    /// A part of the last line was handed out.
    within: bool,
}

impl<R: AsyncBufRead + Unpin> AsyncRead for LineByLine<'_, R> {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        if !this.lines.given.load(Ordering::Relaxed) {
            // `next_quad` polls again at once, so nothing has to wake it.
            this.lines.wanted.store(true, Ordering::Relaxed);
            return Poll::Pending;
        }
        let held = ready!(Pin::new(&mut this.input).poll_fill_buf(context))?;
        this.lines.given.store(false, Ordering::Relaxed);
        let line = held
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(held.len(), |end| end + 1);
        let now = &held[..line.min(buffer.remaining())];
        if !now.is_empty() {
            if !this.within {
                this.lines.count.fetch_add(1, Ordering::Relaxed);
            }
            this.within = !now.ends_with(b"\n");
        }
        buffer.put_slice(now);
        let read = now.len();
        Pin::new(&mut this.input).consume(read);
        Poll::Ready(Ok(()))
    }
}
