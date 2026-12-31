use {
    super::{Command, ContributionStream},
    crate::{
        collector::Described,
        dataset::{CommittedContribution, MAX_CHUNK_BYTES, MAX_CHUNK_QUADS},
        file_identity::IdentifiedFile,
        source_file::SourceFile,
    },
    anyhow::{Result, ensure},
    oxrdf::Quad,
    tokio::sync::oneshot,
};

impl ContributionStream {
    /// The network access of the build this contribution belongs to. Every
    /// request a collector makes goes through it.
    pub fn network(&self) -> &crate::network::Network { &self.writer.network }

    /// State that this contribution also records the run that made it, such as
    /// a copy of an exported graph. Its revision then identifies the content
    /// without the run, and the first record of a revision stands.
    pub fn records_run(&mut self) { self.attempt.records_run(); }

    /// The identifier of the existing `file`, for a contribution about many
    /// files.
    pub async fn file(&self, file: &SourceFile) -> Result<IdentifiedFile> {
        self.writer.file(file).await
    }

    /// Link this contribution to the file that it describes, if it describes
    /// one, and record whether it states RDF. The inner error is about the
    /// file, the outer one is about the graph or about a writer that cannot
    /// identify files.
    pub(crate) async fn describe(
        &self,
        described: Described,
        states_rdf: bool,
    ) -> Result<Result<()>> {
        let file = match described {
            Described::File(file) => {
                if let Some(root) = file.root() {
                    self.writer.sources.add(root);
                }
                if !file.is_built_in() {
                    self.writer.identifier()?;
                }
                match self.writer.file(&file).await {
                    Ok(file) => Some(file),
                    Err(error) => return Ok(Err(error)),
                }
            },
            Described::Pinned(file) => Some(file),
            Described::Address | Described::Project | Described::Unread => None,
            Described::Restated => return Ok(Ok(())),
        };
        let size = file.as_ref().map_or(0, |file| 2 * file.path.len()) + 1024;
        ensure!(
            size <= MAX_CHUNK_BYTES && size <= self.writer.byte_limit,
            "file metadata exceeds byte limit"
        );
        let permit = self
            .writer
            .bytes
            .clone()
            .acquire_many_owned(size as u32)
            .await?;
        let (reply, response) = oneshot::channel();
        self.writer
            .sender
            .send(Command::Describe {
                attempt: self.attempt.clone(),
                file,
                states_rdf,
                _permit: permit,
                reply,
            })
            .await
            .map_err(|_| anyhow::anyhow!("graph writer closed"))?;
        response.await.map_err(|_| {
            anyhow::anyhow!("graph writer stopped before file acknowledgement")
        })??;
        Ok(Ok(()))
    }

    /// Send and acknowledge a bounded chunk; the mutable receiver enforces
    /// producer ordering.
    pub async fn push(&mut self, quads: Vec<Quad>) -> Result<()> {
        ensure!(
            !self.failed,
            "contribution stream has already failed"
        );
        self.flush().await?;
        let result = self.send_chunk(quads).await;
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    /// Bind the observed source revision to this still-current attempt.
    pub async fn set_revision(&mut self, revision: &str) -> Result<()> {
        ensure!(
            !self.failed,
            "contribution stream has already failed"
        );
        let size = revision.len() + 256;
        ensure!(
            size <= MAX_CHUNK_BYTES && size <= self.writer.byte_limit,
            "revision metadata exceeds byte limit"
        );
        let permit = self
            .writer
            .bytes
            .clone()
            .acquire_many_owned(size as u32)
            .await?;
        let (reply, response) = oneshot::channel();
        self.writer
            .sender
            .send(Command::Refine {
                attempt: self.attempt.clone(),
                revision: revision.to_owned(),
                _permit: permit,
                reply,
            })
            .await
            .map_err(|_| anyhow::anyhow!("graph writer closed"))?;
        self.attempt = response.await.map_err(|_| {
            anyhow::anyhow!(
                "graph writer stopped before revision acknowledgement"
            )
        })??;
        self.needs_revision = false;
        Ok(())
    }

    /// Buffer one quad, splitting chunks on both byte count and quad count.
    pub async fn write(&mut self, quad: Quad) -> Result<()> {
        ensure!(
            !self.failed,
            "contribution stream has already failed"
        );
        let size = quad.to_string().len() + 256;
        if size > MAX_CHUNK_BYTES || size > self.writer.byte_limit {
            self.failed = true;
            anyhow::bail!("quad exceeds byte limit");
        }
        if self.pending.len() == MAX_CHUNK_QUADS ||
            self.pending_bytes + size > MAX_CHUNK_BYTES ||
            self.pending_bytes + size > self.writer.byte_limit
        {
            self.flush().await?;
        }
        self.pending_bytes += size;
        self.pending.push(quad);
        Ok(())
    }

    async fn flush(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let quads = std::mem::take(&mut self.pending);
        self.pending_bytes = 0;
        let result = self.send_chunk(quads).await;
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    async fn send_chunk(&self, quads: Vec<Quad>) -> Result<()> {
        ensure!(
            quads.len() <= MAX_CHUNK_QUADS,
            "chunk exceeds quad limit"
        );
        let mut size = 0usize;
        for quad in &quads {
            size = size
                .checked_add(quad.to_string().len() + 256)
                .ok_or_else(|| anyhow::anyhow!("chunk size overflow"))?;
            ensure!(
                size <= MAX_CHUNK_BYTES && size <= self.writer.byte_limit,
                "chunk exceeds byte limit"
            );
        }
        let permit = self
            .writer
            .bytes
            .clone()
            .acquire_many_owned(size as u32)
            .await?;
        let (reply, response) = oneshot::channel();
        self.writer
            .sender
            .send(Command::Chunk {
                attempt: self.attempt.clone(),
                quads,
                _permit: permit,
                reply,
            })
            .await
            .map_err(|_| anyhow::anyhow!("graph writer closed"))?;
        response.await.map_err(|_| {
            anyhow::anyhow!("graph writer stopped before chunk acknowledgement")
        })?
    }

    /// Promote only after every preceding chunk has been acknowledged.
    pub async fn complete(self) -> Result<()> {
        self.commit().await.map(|_| ())
    }

    /// Commit and return a receipt that can be pinned without consulting
    /// mutable heads.
    pub async fn commit(mut self) -> Result<CommittedContribution> {
        ensure!(!self.failed, "cannot complete a failed stream");
        ensure!(
            !self.needs_revision,
            "pending contribution requires an observed source revision"
        );
        self.flush().await?;
        let receipt = self.attempt.receipt();
        let (reply, response) = oneshot::channel();
        self.writer
            .sender
            .send(Command::Complete { attempt: self.attempt, reply })
            .await
            .map_err(|_| anyhow::anyhow!("graph writer closed"))?;
        response.await.map_err(|_| {
            anyhow::anyhow!(
                "graph writer stopped before completion acknowledgement"
            )
        })??;
        Ok(receipt)
    }

    /// Explicitly discard this attempt without replacing the active
    /// contribution.
    pub async fn abort(self) -> Result<()> {
        let (reply, response) = oneshot::channel();
        self.writer
            .sender
            .send(Command::Abort { attempt: self.attempt, reply })
            .await
            .map_err(|_| anyhow::anyhow!("graph writer closed"))?;
        response.await.map_err(|_| {
            anyhow::anyhow!("graph writer stopped before abort acknowledgement")
        })?
    }
}
