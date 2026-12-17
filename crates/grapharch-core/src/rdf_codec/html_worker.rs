//! The HTML+RDFa reader holds non-`Send` tokenizer state (`html5ever`
//! tendrils), so it runs on a dedicated thread. The caller's task stays
//! `Send`: it pumps the input to the worker one chunk at a time and pulls
//! statements back, with at most one chunk and one statement in flight.
use {
    super::RdfCodecError,
    rdf_structural_model::Triple,
    std::{
        pin::Pin,
        task::{Context, Poll},
    },
    tokio::{
        io::{AsyncRead, AsyncReadExt, ReadBuf},
        sync::mpsc,
    },
};

/// The input chunk size handed to the worker.
const CHUNK_BYTES: usize = 8192;

type Statement = Result<Option<Triple>, rdf_rdfa_codec::Error>;

/// The worker-side input: chunks the caller sends on demand.
struct ChunkInput {
    chunks:  mpsc::Receiver<Vec<u8>>,
    current: Vec<u8>,
    offset:  usize,
}

impl AsyncRead for ChunkInput {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        loop {
            if self.offset < self.current.len() {
                let available = &self.current[self.offset..];
                let count = available.len().min(buf.remaining());
                buf.put_slice(&available[..count]);
                self.offset += count;
                return Poll::Ready(Ok(()))
            }
            match self.chunks.poll_recv(cx) {
                // The caller closes the channel at the end of the input.
                Poll::Ready(None) => return Poll::Ready(Ok(())),
                Poll::Ready(Some(chunk)) => {
                    self.current = chunk;
                    self.offset = 0;
                },
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

/// An HTML+RDFa reader on its own thread.
pub(super) struct HtmlWorker<R> {
    input:      R,
    chunks:     Option<mpsc::Sender<Vec<u8>>>,
    statements: mpsc::Receiver<Statement>,
}

impl<R: AsyncRead + Unpin> HtmlWorker<R> {
    pub(super) fn spawn(
        input: R,
        config: rdf_rdfa_codec::Config,
    ) -> Result<Self, RdfCodecError> {
        let (chunk_sender, chunk_receiver) = mpsc::channel(1);
        let (statement_sender, statements) = mpsc::channel(1);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(RdfCodecError::Io)?;
        std::thread::Builder::new()
            .name("grapharch-html-rdfa".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let mut reader = rdf_rdfa_codec::HtmlReader::new(
                        ChunkInput {
                            chunks:  chunk_receiver,
                            current: Vec::new(),
                            offset:  0,
                        },
                        &config,
                    );
                    loop {
                        let next = reader.next().await;
                        let last = !matches!(next, Ok(Some(_)));
                        // A dropped caller ends the worker.
                        if statement_sender.send(next).await.is_err() || last {
                            return
                        }
                    }
                })
            })
            .map_err(RdfCodecError::Io)?;
        Ok(Self { input, chunks: Some(chunk_sender), statements })
    }

    /// The worker's next statement, feeding it input while it waits.
    pub(super) async fn next(&mut self) -> Statement {
        loop {
            let Some(chunks) = self.chunks.clone() else {
                return self.statements.recv().await.unwrap_or(Ok(None))
            };
            tokio::select! {
                statement = self.statements.recv() => {
                    return statement.unwrap_or(Ok(None))
                },
                permit = chunks.reserve() => {
                    let Ok(permit) = permit else {
                        self.chunks = None;
                        continue
                    };
                    // bounded: one chunk.
                    let mut chunk = vec![0; CHUNK_BYTES];
                    let count = self
                        .input
                        .read(&mut chunk)
                        .await
                        .map_err(rdf_rdfa_codec::Error::Io)?;
                    if count == 0 {
                        drop(permit);
                        self.chunks = None;
                    } else {
                        chunk.truncate(count);
                        permit.send(chunk);
                    }
                },
            }
        }
    }
}
