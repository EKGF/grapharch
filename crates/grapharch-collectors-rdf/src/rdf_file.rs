use {
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile as File,
    async_trait::async_trait,
    grapharch_collector_support::{
        blank_nodes::BlankNodes,
        hashing_reader::HashingReader,
        source::{FileInput, MAX_RDF_BYTES},
    },
    grapharch_core::{
        Collector,
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        rdf_codec::{Head, QuadReader, RdfSyntax, ReadBounds, SourceSyntax},
        rdf_target::SourceText,
        writer::ContributionStream,
    },
    sha2::{Digest, Sha256},
    std::path::PathBuf,
    tokio::io::{AsyncReadExt, BufReader},
};

/// Imports one RDF document, preserving its named graphs and assertions.
pub struct RdfFile(FileInput, bool, bool);

/// Stable diagnostic code of an undeclared GraphArch term in content.
pub(crate) const UNKNOWN_TERM: &str = "unknown-grapharch-term";

/// Stable diagnostic code of a content RDF file that could not be parsed.
pub(crate) const INVALID_RDF: &str = "invalid-rdf-file-skipped";

impl RdfFile {
    /// Configure one RDF source. Unsupported formats are rejected during
    /// collection.
    pub fn new(project: &str, collector: &str, path: PathBuf) -> Result<Self> {
        Ok(Self(
            FileInput::new(project, collector, path)?,
            false,
            false,
        ))
    }

    /// Also retain the source's exact text, which an RDF renderer target
    /// that names this collector use publishes.
    pub fn retaining_text(mut self, retain: bool) -> Self {
        self.1 = retain;
        self
    }

    /// A content file, not configuration: when it cannot be parsed it is
    /// skipped with an `invalid-rdf-file-skipped` quality issue instead of
    /// failing the build.
    pub fn as_content(mut self) -> Self {
        self.2 = true;
        self
    }

    async fn report_unknown(
        &self,
        stream: &mut ContributionStream,
        term: &str,
        role: grapharch_core::declared_terms::TermRole,
    ) -> Result<()> {
        let source = self.0.source()?;
        Observer {
            project: self.0.project.as_str(),
            processor: self.0.collector.as_str(),
            source,
        }
        .contribute(
            stream,
            &oxrdf::NamedNode::new(self.0.project.as_str())?,
            Diagnostic::new(
                Severity::Warning,
                UNKNOWN_TERM,
                format!(
                    "{term} is not a GraphArch term this release declares; \
                     its statements used as a {} are left out",
                    role.name()
                ),
                term,
            )
            .at(SourceLocation::file(source))
            .suggest(
                "Correct the term, or build with a newer GraphArch that \
                 declares it",
            ),
        )
        .await
    }

    /// The syntax of the file, from its extension confirmed by its first
    /// bytes.
    async fn syntax(&self) -> Result<RdfSyntax> {
        let head = Head::of_file(&self.0.path).await?;
        match SourceSyntax::detect(&self.0.path, &head) {
            Some(SourceSyntax::Rdf(syntax)) => Ok(syntax),
            Some(SourceSyntax::Owl(syntax)) => {
                anyhow::bail!(
                    "{} is {syntax}, which the OWL Collector Suite reads",
                    self.0.path.display()
                )
            },
            None => {
                anyhow::bail!(
                    "unsupported RDF format: {}",
                    self.0.path.display()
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
        let file = File::open(&self.0.path).await?;
        let mut reader = QuadReader::new(
            BufReader::new(file).take(MAX_RDF_BYTES),
            syntax,
            base,
            bounds(),
        )?;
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

    async fn retain(
        &self,
        stream: &mut ContributionStream,
        format: RdfSyntax,
        base: &str,
        revision: &str,
    ) -> Result<()> {
        let bytes =
            async_fs_io::read_bounded(&self.0.path, MAX_RDF_BYTES as usize)
                .await?;
        ensure!(
            bytes.len() as u64 <= MAX_RDF_BYTES &&
                format!("rdf-v2:{}", hex::encode(Sha256::digest(&bytes))) ==
                    revision,
            "RDF source changed during collection"
        );
        let text = String::from_utf8(bytes).map_err(|_| {
            anyhow::anyhow!("a published RDF source must be UTF-8 text")
        })?;
        let processor = oxrdf::NamedNode::new(self.0.collector.as_str())?;
        for quad in
            SourceText::new(text, format.media_type(), base)?.quads(&processor)
        {
            stream.write(quad).await?;
        }
        Ok(())
    }

    async fn digest(&self) -> Result<String> {
        let mut file = File::open(&self.0.path).await?;
        let mut buffer = [0; 16384];
        let mut hash = Sha256::new();
        let mut size = 0;
        loop {
            let count = file.read(&mut buffer).await?;
            if count == 0 {
                break;
            }
            size += count as u64;
            ensure!(
                size <= MAX_RDF_BYTES,
                "RDF source exceeds configured byte limit"
            );
            hash.update(&buffer[..count]);
        }
        Ok(format!("rdf-v2:{}", hex::encode(hash.finalize())))
    }
}

#[async_trait]
impl Collector for RdfFile {
    fn identity(&self) -> Result<grapharch_core::SourceIdentity<'_>> {
        self.0.identity()
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let format = self.syntax().await?;
        let raw_revision = self.digest().await?;
        let base = url::Url::from_file_path(
            async_fs_io::canonicalize(&self.0.path).await?,
        )
        .map_err(|_| anyhow::anyhow!("invalid source file URL"))?;
        let revision = format!("{raw_revision}:base:{base}");
        if self.2 &&
            let Some(error) =
                self.syntax_error(format, base.as_str()).await?
        {
            let source = self.0.source()?;
            let location = SourceLocation::file(source);
            Observer {
                project: self.0.project.as_str(),
                processor: self.0.collector.as_str(),
                source,
            }
            .contribute(
                stream,
                &oxrdf::NamedNode::new(self.0.project.as_str())?,
                Diagnostic::new(
                    Severity::Error,
                    INVALID_RDF,
                    format!("{error}; the file is skipped"),
                    source,
                )
                .at(location)
                .suggest("Fix the reported RDF syntax error"),
            )
            .await?;
            return Ok(format!("{raw_revision}:skipped"))
        }
        let file = File::open(&self.0.path).await?;
        let mut observed =
            HashingReader::new(BufReader::new(file), MAX_RDF_BYTES);
        let mut blanks = BlankNodes::new(
            self.0.project.as_str(),
            self.0.collector.as_str(),
            self.0.source()?,
            &revision,
        );
        let mut parser =
            QuadReader::new(&mut observed, format, base.as_str(), bounds())?;
        let mut modules =
            grapharch_collector_support::module_hints::ModuleHints::default();
        // bounded: one entry per distinct undeclared GraphArch term.
        let mut unknown = std::collections::BTreeSet::new();
        while let Some(quad) = parser.next_quad().await? {
            let quad = blanks.normalize(quad);
            // In content, a statement with an undeclared GraphArch term is
            // left out with one issue per term; in definitions it is fatal.
            if self.2 &&
                let Some((term, role)) =
                    grapharch_core::declared_terms::Vocabulary::unknown_in(
                        &quad,
                    )
            {
                if unknown.len() < 256 && unknown.insert(term.clone()) {
                    self.report_unknown(stream, &term, role).await?;
                }
                continue;
            }
            modules.observe(&quad)?;
            if quad.predicate.as_str() == grapharch_core::MARKDOWN_DESCRIPTION &&
                let oxrdf::Term::Literal(body) = &quad.object
            {
                for reference in grapharch_collector_support::reference_facts::describe_description(
                    &self.0,
                    &quad.subject.to_string(),
                    body.value(),
                ) {
                    stream.write(reference).await?;
                }
            }
            stream.write(quad).await?;
        }
        drop(parser);
        for quad in modules.finish()? {
            stream.write(quad).await?;
        }
        if raw_revision != observed.revision() {
            anyhow::bail!("RDF source changed during collection");
        }
        if self.1 {
            self.retain(stream, format, base.as_str(), &raw_revision)
                .await?;
        }
        Ok(revision)
    }
}

/// The codec bounds of one RDF source.
fn bounds() -> ReadBounds {
    ReadBounds::for_document(
        std::num::NonZeroUsize::new(MAX_RDF_BYTES as usize)
            .expect("the RDF byte limit is positive"),
    )
}
