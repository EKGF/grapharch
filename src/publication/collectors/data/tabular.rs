//! Tabular source metadata captured with Triplify and retained as raw RDF.

use {
    crate::publication::{
        collectors::support::source::FileInput,
        core::{
            Collector,
            SourceIdentity,
            dataset::identity,
            writer::ContributionStream,
        },
    },
    anyhow::{Context, Result, ensure},
    async_fs_io::{self as fs, AsyncFile as File},
    async_trait::async_trait,
    oxrdf::{NamedNode, Term},
    std::path::PathBuf,
    triplify::{
        emit::QuadBatch,
        metadata::{DelimitedFormat, DelimitedSource},
        source::SourceKind,
        vocab::spdx,
    },
};

/// Collector for one CSV or TSV header and its source provenance.
pub struct TabularFile {
    input:    FileInput,
    location: Option<NamedNode>,
}

impl TabularFile {
    /// Select the local input and optionally supply its original location IRI.
    /// A revision-qualified location describes the bytes selected by the
    /// caller. The local source path still identifies the contribution owner.
    pub fn new(
        project: &str,
        collector: &str,
        path: PathBuf,
        location: Option<&str>,
    ) -> Result<Self> {
        Ok(Self {
            input:    FileInput::new(project, collector, path)?,
            location: location.map(NamedNode::new).transpose()?,
        })
    }
}

#[async_trait]
impl Collector for TabularFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> { self.input.identity() }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let path = &self.input.path;
        let format = match SourceKind::from_path(path) {
            Some(SourceKind::Csv) => DelimitedFormat::Csv,
            Some(SourceKind::Tsv) => DelimitedFormat::Tsv,
            _ => anyhow::bail!("expected a CSV or TSV source"),
        };
        ensure!(
            fs::symlink_metadata(path).await?.is_file(),
            "tabular source must be a regular file"
        );
        let file = File::open(path).await?;
        let size = file.metadata().await?.len();
        let location = match &self.location {
            Some(location) => location.clone(),
            None => {
                let path = fs::canonicalize(path).await?;
                let url = url::Url::from_file_path(path).map_err(|()| {
                    anyhow::anyhow!("invalid tabular source file URL")
                })?;
                NamedNode::new(url.as_str())?
            },
        };
        let name = path
            .file_name()
            .and_then(|part| part.to_str())
            .context("tabular source needs a UTF-8 file name")?;
        let source = DelimitedSource::new(
            format,
            location.clone(),
            name.to_owned(),
            size,
        );
        let owner = self.identity()?;
        let graph = identity("tabular-source-graph", &[
            owner.project,
            owner.processor,
            owner.source,
        ]);
        let (send, receive) = flume::bounded(1);
        let (_, digest) = tokio::try_join!(
            source.capture(file, graph, send),
            retain(receive, stream)
        )?;
        Ok(format!("tabular-v1:{digest}:{location}"))
    }
}

async fn retain(
    receiver: flume::Receiver<QuadBatch>,
    stream: &mut ContributionStream,
) -> Result<String> {
    let mut checksum = None;
    while let Ok(batch) = receiver.recv_async().await {
        for quad in batch.into_quads(true) {
            if quad.predicate == spdx::CHECKSUM_VALUE {
                let Term::Literal(value) = &quad.object else {
                    anyhow::bail!("tabular checksum must be a literal");
                };
                ensure!(
                    checksum.replace(value.value().to_owned()).is_none(),
                    "tabular capture yielded more than one checksum"
                );
            }
            stream.write(quad).await?;
        }
    }
    checksum.context("tabular capture did not yield a checksum")
}
