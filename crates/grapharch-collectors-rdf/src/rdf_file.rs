use {
    anyhow::{Result, bail, ensure},
    async_fs_io::AsyncFile as File,
    async_trait::async_trait,
    grapharch_collector_support::{
        hashing_reader::HashingReader,
        oversized::Oversized,
        rdf_contribution::RdfContribution,
        retained_text::RetainedText,
        source::{FileInput, MAX_RDF_BYTES},
        source_part::SourcePart,
    },
    grapharch_core::{
        Collector,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        source_file::SourceFile,
        writer::ContributionStream,
    },
    grapharch_rdf_io::rdf::{
        FailedLine,
        Head,
        QuadReader,
        RdfSyntax,
        ReadBounds,
        SourceSyntax,
    },
    oxrdf::NamedNode,
    sha2::{Digest, Sha256},
    std::{collections::BTreeSet, sync::Arc},
    tokio::io::{AsyncReadExt, BufReader},
};

/// Imports one RDF document, preserving its named graphs and assertions.
pub struct RdfFile {
    input:       FileInput,
    retain_text: bool,
    content:     bool,
    part:        Option<SourcePart>,
    // bounded: resources of budgeted definitions files.
    omitted:     Arc<BTreeSet<NamedNode>>,
}

/// Stable diagnostic code of a content RDF file that could not be parsed.
pub(crate) const INVALID_RDF: &str = "invalid-rdf-file-skipped";

impl RdfFile {
    /// Configure one RDF source. Unsupported formats are rejected during
    /// collection.
    pub fn new(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
    ) -> Result<Self> {
        Ok(Self {
            input:       FileInput::new(project, collector, file)?,
            retain_text: false,
            content:     false,
            part:        None,
            omitted:     Arc::default(),
        })
    }

    /// Also retain the source's exact text, which an RDF renderer target
    /// that names this collector use publishes.
    pub fn retaining_text(mut self, retain: bool) -> Self {
        self.retain_text = retain;
        self
    }

    /// A content file, not configuration: when it cannot be parsed it is
    /// skipped with an `invalid-rdf-file-skipped` quality issue instead of
    /// failing the build.
    pub fn as_content(mut self) -> Self {
        self.content = true;
        self
    }

    /// Collect only `part` of the file.
    pub fn with_part(mut self, part: Option<SourcePart>) -> Self {
        self.part = part;
        self
    }

    /// Leave out what the file states about the resources `omitted`, and the
    /// statements that name them.
    pub fn omitting(mut self, omitted: Arc<BTreeSet<NamedNode>>) -> Self {
        self.omitted = omitted;
        self
    }

    /// The syntax of the file, from its extension confirmed by its first
    /// bytes.
    async fn syntax(&self) -> Result<RdfSyntax> {
        let head = Head::of_file(self.input.path()).await?;
        match SourceSyntax::detect(self.input.path(), &head) {
            Some(SourceSyntax::Rdf(syntax)) => Ok(syntax),
            Some(SourceSyntax::Owl(syntax)) => {
                bail!(
                    "{} is {syntax}, which the OWL Collector Suite reads",
                    self.input.path().display()
                )
            },
            None => {
                bail!(
                    "unsupported RDF format: {}",
                    self.input.path().display()
                )
            },
        }
    }

    /// The first failure the document itself causes, when it has one.
    async fn syntax_error(
        &self,
        syntax: RdfSyntax,
        base: &str,
    ) -> Result<Option<String>> {
        let file = File::open(self.input.path()).await?;
        let mut reader =
            QuadReader::new(BufReader::new(file), syntax, base, bounds())?;
        loop {
            match reader.next_quad().await {
                Ok(Some(_)) => {},
                Ok(None) => return Ok(None),
                Err(error) if error.is_document_error() => {
                    return Ok(Some(error.to_string()))
                },
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// The line at which the document stops being valid.
    async fn failed_line(
        &self,
        syntax: RdfSyntax,
        base: &str,
    ) -> Result<usize> {
        let file = File::open(self.input.path()).await?;
        Ok(
            FailedLine::of(BufReader::new(file), syntax, base, bounds())
                .await?,
        )
    }

    /// The revision of the contribution: `revision` of the file, and what is
    /// left out of it.
    fn selected(&self, revision: String) -> String {
        if self.omitted.is_empty() {
            return revision;
        }
        let mut hash = Sha256::new();
        for resource in self.omitted.iter() {
            hash.update(resource.as_str());
            hash.update([0]);
        }
        format!(
            "{revision}:without:{}",
            hex::encode(hash.finalize())
        )
    }

    async fn digest(&self) -> Result<String> {
        let mut file = File::open(self.input.path()).await?;
        let mut buffer = [0; 16384];
        let mut hash = Sha256::new();
        loop {
            let count = file.read(&mut buffer).await?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        Ok(format!("rdf-v2:{}", hex::encode(hash.finalize())))
    }
}

#[async_trait]
impl Collector for RdfFile {
    fn identity(&self) -> Result<grapharch_core::SourceIdentity<'_>> {
        self.input.identity()
    }

    fn role(&self) -> grapharch_core::SourceRole {
        if self.content {
            grapharch_core::SourceRole::Content
        } else {
            grapharch_core::SourceRole::Definition
        }
    }

    fn states_rdf(&self) -> bool { !self.input.file.is_built_in() }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let format = self.syntax().await?;
        let oversized = Oversized::of_file(self.input.path()).await?;
        ensure!(
            self.content || oversized.is_none(),
            "{} has more than {MAX_RDF_BYTES} bytes, the limit of one RDF \
             source",
            self.input.path().display()
        );
        let raw_revision = self.digest().await?;
        if let Some(oversized) = oversized {
            oversized
                .report(
                    stream,
                    self.input.identity()?,
                    &self.input.file_name(),
                )
                .await?;
            return Ok(format!("{raw_revision}:skipped"))
        }
        let base = self.input.file.base()?;
        let revision = format!("{raw_revision}:base:{base}");
        if self.content &&
            let Some(error) =
                self.syntax_error(format, base.as_str()).await?
        {
            let source = self.input.source();
            let line = self.failed_line(format, base.as_str()).await?;
            let location = match u32::try_from(line) {
                Ok(line) => SourceLocation::line(source, line),
                Err(_) => SourceLocation::file(source),
            };
            Observer {
                project: self.input.project.as_str(),
                processor: self.input.collector.as_str(),
                source,
            }
            .contribute(
                stream,
                &NamedNode::new(self.input.project.as_str())?,
                Diagnostic::new(
                    Severity::Error,
                    INVALID_RDF,
                    format!("{error}; the file is skipped"),
                    source,
                )
                .at(location)
                .suggest(
                    "Fix the reported RDF syntax error, at that line or \
                     before it",
                ),
            )
            .await?;
            return Ok(format!("{raw_revision}:skipped"))
        }
        let file = File::open(self.input.path()).await?;
        let mut observed =
            HashingReader::new(BufReader::new(file), MAX_RDF_BYTES);
        let mut contribution =
            RdfContribution::new(&self.input, &revision, self.content)?
                .with_part(self.part.clone())
                .omitting(self.omitted.clone());
        let mut parser =
            QuadReader::new(&mut observed, format, base.as_str(), bounds())?;
        loop {
            let quad = match parser.next_quad().await {
                Ok(Some(quad)) => quad,
                Ok(None) => break,
                Err(error) if error.is_document_error() => {
                    let line = self.failed_line(format, base.as_str()).await?;
                    bail!("{error}, at or before line {line}")
                },
                Err(error) => return Err(error.into()),
            };
            contribution.accept(stream, quad).await?;
        }
        drop(parser);
        contribution.finish(stream).await?;
        if raw_revision != observed.revision() {
            bail!("RDF source changed during collection");
        }
        if self.retain_text {
            RetainedText::new(
                &self.input,
                raw_revision.trim_start_matches("rdf-v2:"),
            )
            .write(
                stream,
                format.media_type(),
                base.as_str(),
                self.content,
            )
            .await?;
        }
        Ok(self.selected(revision))
    }
}

/// The codec bounds of one RDF source.
fn bounds() -> ReadBounds {
    ReadBounds::for_document(
        std::num::NonZeroUsize::new(MAX_RDF_BYTES as usize)
            .expect("the RDF byte limit is positive"),
    )
}
