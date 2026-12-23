//! Tabular source metadata captured with Triplify and retained as raw RDF.

use {
    anyhow::{Context, Result, ensure},
    async_fs_io::{
        AsyncFile as File,
        {self as fs},
    },
    async_trait::async_trait,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        Collector,
        SourceIdentity,
        dataset::identity,
        rdf_codec::TermBridge,
        writer::ContributionStream,
    },
    rdf_structural_model::Term,
    std::path::PathBuf,
    triplify::{
        emit::QuadBatch,
        metadata::{DelimitedFormat, DelimitedSource},
        source::SourceKind,
        term::Node,
        vocab::spdx,
    },
};

/// Collector for one CSV or TSV header and its source provenance.
pub struct TabularFile {
    input:    FileInput,
    location: Option<Node>,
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
            location: location.map(Node::parse).transpose()?,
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
                Node::parse(url.as_str())?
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
            source.capture(file, Node::parse(graph.as_str())?, send),
            retain(receive, stream)
        )?;
        Ok(format!(
            "tabular-v1:{digest}:{}",
            location.as_ref()
        ))
    }
}

async fn retain(
    receiver: flume::Receiver<QuadBatch>,
    stream: &mut ContributionStream,
) -> Result<String> {
    let mut checksum = None;
    while let Ok(batch) = receiver.recv_async().await {
        for quad in batch.into_quads(true) {
            let triple = quad.triple();
            if *triple.predicate() == spdx::CHECKSUM_VALUE {
                let Term::Literal(value) = triple.object() else {
                    anyhow::bail!("tabular checksum must be a literal");
                };
                ensure!(
                    checksum.replace(value.lexical().to_owned()).is_none(),
                    "tabular capture yielded more than one checksum"
                );
            }
            stream.write(TermBridge::quad(&quad)?).await?;
        }
    }
    checksum.context("tabular capture did not yield a checksum")
}
