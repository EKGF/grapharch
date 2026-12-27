//! One serialization being written: its file and the codec writing it. A
//! format that fails is removed again and reported, never left half written.
use {
    super::{Download, DownloadFormat, SkipReason, Skipped},
    anyhow::Result,
    async_fs_io::AsyncFile,
    grapharch_rdf_io::{
        owl::{OwlEvent, OwlWriter},
        rdf::{RdfWriter, SourceSyntax},
    },
    iri_rfc3987::Iri,
    rdf_structural_model as model,
    std::path::{Path, PathBuf},
    tokio::io::BufWriter,
};

/// The bytes buffered before a write reaches the file.
const WRITE_BUFFER: usize = 64 << 10;

type Sink = BufWriter<AsyncFile>;

enum Codec {
    Rdf(RdfWriter<Sink>),
    Owl(Box<OwlWriter<Sink>>),
}

/// A serialization under way, or the reason it was abandoned.
pub(crate) struct Output {
    format: DownloadFormat,
    path:   PathBuf,
    state:  Result<Codec, SkipReason>,
}

impl Output {
    /// Start writing `format` as `stem.extension` in `directory`.
    pub(crate) async fn create(
        directory: &Path,
        stem: &str,
        format: DownloadFormat,
        base: &Iri<String>,
    ) -> Result<Self> {
        let path = directory.join(format!("{stem}.{}", format.extension()));
        let sink = BufWriter::with_capacity(
            WRITE_BUFFER,
            AsyncFile::create(&path).await?,
        );
        let state = match format.syntax() {
            SourceSyntax::Rdf(syntax) => {
                { RdfWriter::new(sink, syntax, base).map(Codec::Rdf) }.map_err(
                    |error| {
                        SkipReason::Unwritable { message: error.to_string() }
                    },
                )
            },
            SourceSyntax::Owl(syntax) => {
                {
                    OwlWriter::new(sink, syntax, base)
                        .map(|writer| Codec::Owl(Box::new(writer)))
                }
                .map_err(|error| {
                    SkipReason::Unwritable { message: error.to_string() }
                })
            },
        };
        Ok(Self { format, path, state })
    }

    /// The syntax the output writes.
    pub(crate) fn syntax(&self) -> SourceSyntax { self.format.syntax() }

    /// Write one statement; a refusal abandons the format.
    pub(crate) async fn quad(&mut self, quad: &model::Quad) {
        if let Ok(Codec::Rdf(writer)) = &mut self.state &&
            let Err(error) = writer.write(quad).await
        {
            self.state =
                Err(SkipReason::Unwritable { message: error.to_string() });
        }
    }

    /// Write one OWL event; a refusal abandons the format.
    pub(crate) async fn event(&mut self, event: &OwlEvent) {
        if let Ok(Codec::Owl(writer)) = &mut self.state &&
            let Err(error) = writer.write(event).await
        {
            self.state =
                Err(SkipReason::Unwritable { message: error.to_string() });
        }
    }

    /// Abandon the format for `reason` when it holds a single graph.
    pub(crate) fn abandon_unless_datasets(&mut self, reason: SkipReason) {
        if let SourceSyntax::Rdf(syntax) = self.format.syntax() &&
            !syntax.holds_datasets()
        {
            self.abandon(reason);
        }
    }

    /// Abandon the format for `reason`, unless it already failed.
    pub(crate) fn abandon(&mut self, reason: SkipReason) {
        if self.state.is_ok() {
            self.state = Err(reason);
        }
    }

    /// Leave the format out for `reason`, whatever its writer reported: the
    /// source itself has no form the format could hold.
    pub(crate) fn refuse(&mut self, reason: SkipReason) {
        self.state = Err(reason);
    }

    /// Finish the file and list it, or remove it and report why.
    pub(crate) async fn finish(
        self,
        downloads: &mut super::Downloads,
    ) -> Result<()> {
        let finished = match self.state {
            Ok(Codec::Rdf(writer)) => {
                writer.finish().await.map(drop).map_err(|error| {
                    SkipReason::Unwritable { message: error.to_string() }
                })
            },
            Ok(Codec::Owl(writer)) => {
                writer.finish().await.map_err(|error| {
                    SkipReason::Unwritable { message: error.to_string() }
                })
            },
            Err(reason) => Err(reason),
        };
        match finished {
            Ok(()) => {
                downloads.files.push(Download {
                    file:       self
                        .path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or_else(|| {
                            anyhow::anyhow!("invalid download name")
                        })?
                        .to_owned(),
                    format:     Some(self.format),
                    media_type: self.format.media_type(),
                    label:      self.format.label(),
                });
            },
            Err(reason) => {
                async_fs_io::remove_file(&self.path).await?;
                downloads
                    .skipped
                    .push(Skipped { format: self.format, reason });
            },
        }
        Ok(())
    }
}
