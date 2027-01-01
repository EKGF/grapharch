//! The original bytes of one source file, kept in the knowledge graph in
//! bounded chunks: what a package of the file is made of, byte for byte,
//! after the source tree is gone.
//!
//! The bytes are stated of a version of the file, which is found from the one
//! identifier that every collector of the file uses. What another collector
//! reads from the file, such as its statements or its text with normalised
//! line endings, is not changed by this.
use {
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile,
    async_trait::async_trait,
    base64::{Engine, engine::general_purpose::STANDARD},
    grapharch_core::{
        Collector,
        Described,
        SourceIdentity,
        dataset::identity,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        namespace::{RDF_TYPE, term},
        original_file::{
            CHUNK_BYTES,
            MAX_BUILD_BYTES,
            MAX_FILE_BYTES,
            OMITTED_SIZE,
            PROCESSOR,
        },
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    sha2::{Digest, Sha256},
    tokio::io::{AsyncRead, AsyncReadExt},
};

const MIB: u64 = 1024 * 1024;

/// Why the bytes of a file are not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftOut {
    /// The file has more than [`MAX_FILE_BYTES`].
    TooLarge,
    /// The files before it already have [`MAX_BUILD_BYTES`].
    NoRoom,
}

impl LeftOut {
    /// Stable diagnostic code of a file that the build has no room for.
    const NO_ROOM: &'static str = "original-file-without-room";
    /// Stable diagnostic code of a file above the size of one file.
    const TOO_LARGE: &'static str = "original-file-too-large";

    fn diagnostic(self, name: &str, size: u64) -> Diagnostic {
        let (code, message, suggestion) = match self {
            Self::TooLarge => {
                (
                    Self::TOO_LARGE,
                    format!(
                        "{name} has {size} bytes, more than the {} MiB of one \
                         file that is kept unchanged; it is left out of every \
                         package",
                        MAX_FILE_BYTES / MIB
                    ),
                    "Make the file smaller, or move it out of the directory \
                     of the use case",
                )
            },
            Self::NoRoom => {
                (
                    Self::NO_ROOM,
                    format!(
                        "{name}, of {size} bytes, is left out of every \
                         package: one build keeps at most {} MiB of files \
                         unchanged, and the files before it have that much",
                        MAX_BUILD_BYTES / MIB
                    ),
                    "Leave out files that no package needs with a \
                     .grapharchignore file, ga:excludeSourcePath or \
                     ga:excludeSourcePattern",
                )
            },
        };
        Diagnostic::new(Severity::Warning, code, message, name)
            .at(SourceLocation::file(name))
            .suggest(suggestion)
    }
}

/// How much room a build has left for the bytes of its files. The files are
/// offered in the order of their paths, so the same ones are kept each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OriginalRoom(u64);

impl Default for OriginalRoom {
    fn default() -> Self { Self(MAX_BUILD_BYTES) }
}

impl OriginalRoom {
    /// Whether a file of `size` bytes still fits, which then takes its room.
    /// A file above the size of one file takes none: it is never kept.
    fn take(&mut self, size: u64) -> bool {
        if size > MAX_FILE_BYTES {
            return true;
        }
        match self.0.checked_sub(size) {
            Some(rest) => {
                self.0 = rest;
                true
            },
            None => false,
        }
    }
}

/// Collector of the original bytes of one file.
pub struct OriginalFile {
    project: NamedNode,
    file:    SourceFile,
    /// Whether the build has room for the bytes.
    room:    bool,
}

impl OriginalFile {
    /// The bytes of `file`, for `project`, as far as `room` has room for
    /// them. Only the size of the file is read here.
    pub async fn new(
        project: &NamedNode,
        file: SourceFile,
        room: &mut OriginalRoom,
    ) -> Result<Self> {
        let size = async_fs_io::metadata(file.path()).await?.len();
        Ok(Self {
            project: project.clone(),
            file,
            room: room.take(size),
        })
    }

    async fn fact(
        stream: &mut ContributionStream,
        subject: &NamedNode,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) -> Result<()> {
        stream
            .write(Quad::new(
                subject.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            ))
            .await
    }

    /// Fill `buffer` from `file`, so that every chunk but the last one is
    /// full whatever the operating system returns from one read.
    async fn fill(
        file: &mut (impl AsyncRead + Unpin),
        buffer: &mut [u8],
    ) -> Result<usize> {
        let mut filled = 0;
        while filled < buffer.len() {
            let read = file.read(&mut buffer[filled..]).await?;
            if read == 0 {
                break;
            }
            filled += read;
        }
        Ok(filled)
    }

    /// The SHA-256 digest of the file, which has `size` bytes.
    async fn digest(&self, size: u64) -> Result<String> {
        let mut file = AsyncFile::open(self.file.path()).await?;
        let mut buffer = vec![0_u8; CHUNK_BYTES]; // bounded: one chunk.
        let mut hash = Sha256::new();
        let mut total = 0_u64;
        loop {
            let length = Self::fill(&mut file, &mut buffer).await?;
            if length == 0 {
                break;
            }
            total += length as u64;
            ensure!(
                total <= size,
                "{} changed during collection",
                self.file.name()
            );
            hash.update(&buffer[..length]);
        }
        ensure!(
            total == size,
            "{} changed during collection",
            self.file.name()
        );
        Ok(hex::encode(hash.finalize()))
    }

    /// Write the bytes as the chunks of `version`, and fail unless they still
    /// have `size` bytes and the digest `digest`.
    async fn chunks(
        &self,
        stream: &mut ContributionStream,
        version: &NamedNode,
        size: u64,
        digest: &str,
    ) -> Result<()> {
        let mut file = AsyncFile::open(self.file.path()).await?;
        let mut buffer = vec![0_u8; CHUNK_BYTES]; // bounded: one chunk.
        let mut hash = Sha256::new();
        let mut total = 0_u64;
        let mut index = 0_u32;
        loop {
            let length = Self::fill(&mut file, &mut buffer).await?;
            if length == 0 {
                break;
            }
            total += length as u64;
            ensure!(
                total <= size,
                "{} changed during collection",
                self.file.name()
            );
            hash.update(&buffer[..length]);
            let chunk = identity("original-file-chunk", &[
                version.as_str(),
                &index.to_string(),
            ]);
            Self::fact(stream, version, term("chunk"), chunk.clone()).await?;
            Self::fact(
                stream,
                &chunk,
                term("order"),
                Literal::from(index),
            )
            .await?;
            Self::fact(
                stream,
                &chunk,
                term("base64"),
                Literal::new_simple_literal(STANDARD.encode(&buffer[..length])),
            )
            .await?;
            index += 1;
        }
        ensure!(
            total == size && hex::encode(hash.finalize()) == digest,
            "{} changed during collection",
            self.file.name()
        );
        Ok(())
    }

    /// Record that the bytes are not kept, and report it.
    async fn leave_out(
        &self,
        stream: &mut ContributionStream,
        file: &NamedNode,
        size: u64,
        reason: LeftOut,
    ) -> Result<String> {
        Self::fact(
            stream,
            file,
            term(OMITTED_SIZE),
            Literal::from(i64::try_from(size)?),
        )
        .await?;
        Observer {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.file.name(),
        }
        .contribute(
            stream,
            &self.project,
            reason.diagnostic(self.file.name(), size),
        )
        .await?;
        Ok(format!("original-file-v1:{reason:?}:{size}"))
    }
}

#[async_trait]
impl Collector for OriginalFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   self.project.as_str(),
            processor: PROCESSOR,
            source:    self.file.name(),
            describes: Described::File(self.file.clone()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let size = async_fs_io::metadata(self.file.path()).await?.len();
        let identified = stream.file(&self.file).await?;
        let file = NamedNode::from(identified.iri);
        Self::fact(
            stream,
            &file,
            term("filePath"),
            Literal::new_simple_literal(identified.path),
        )
        .await?;
        if size > MAX_FILE_BYTES {
            return self.leave_out(stream, &file, size, LeftOut::TooLarge).await;
        }
        if !self.room {
            return self.leave_out(stream, &file, size, LeftOut::NoRoom).await;
        }
        let digest = self.digest(size).await?;
        let version = identity("file-version", &[file.as_str(), &digest]);
        Self::fact(
            stream,
            &file,
            term("fileVersion"),
            version.clone(),
        )
        .await?;
        Self::fact(
            stream,
            &version,
            NamedNode::new_unchecked(RDF_TYPE),
            term("SourceFileVersion"),
        )
        .await?;
        Self::fact(
            stream,
            &version,
            term("contentDigest"),
            Literal::new_simple_literal(&digest),
        )
        .await?;
        Self::fact(
            stream,
            &version,
            term("contentSize"),
            Literal::from(i64::try_from(size)?),
        )
        .await?;
        self.chunks(stream, &version, size, &digest).await?;
        Ok(format!("original-file-v1:{digest}"))
    }
}

#[cfg(test)]
mod tests;
