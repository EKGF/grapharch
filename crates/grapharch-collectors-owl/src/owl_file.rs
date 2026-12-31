//! One OWL 2 document in a structural syntax, mapped to RDF.
use {
    crate::diagnostics::{NotMapped, OwlIssues},
    anyhow::Result,
    async_fs_io::AsyncFile as File,
    async_trait::async_trait,
    grapharch_collector_support::{
        hashing_reader::HashingReader,
        oversized::Oversized,
        rdf_contribution::RdfContribution,
        retained_text::RetainedText,
        source::{FileInput, MAX_RDF_BYTES},
    },
    grapharch_core::{
        Collector,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    grapharch_rdf_io::{
        owl::{
            DeclaredProperties,
            Mapped,
            OwlEvent,
            OwlReadBounds,
            OwlReader,
            OwlToRdf,
        },
        rdf::{Head, OwlSyntax, SourceSyntax, TermBridge},
    },
    oxrdf::GraphName,
    std::num::NonZeroUsize,
    tokio::io::{AsyncRead, BufReader},
};

/// Collects one OWL Functional, Manchester, OWL/XML or OWL/JSON document. Each
/// axiom is mapped to RDF on its own, so the document is never held whole.
pub struct OwlFile {
    input:   FileInput,
    content: bool,
    retain:  bool,
}

const BOUNDS: OwlReadBounds = OwlReadBounds::for_document(
    NonZeroUsize::new(MAX_RDF_BYTES as usize).unwrap(),
);

impl OwlFile {
    /// Configure one OWL source.
    pub fn new(
        project: &str,
        collector: &str,
        file: impl Into<SourceFile>,
    ) -> Result<Self> {
        Ok(Self {
            input:   FileInput::new(project, collector, file)?,
            content: false,
            retain:  false,
        })
    }

    /// A content file, not configuration: when it cannot be read it is
    /// skipped with an `invalid-owl-file-skipped` quality issue instead of
    /// failing the build.
    pub fn as_content(mut self) -> Self {
        self.content = true;
        self
    }

    /// Also retain the document's exact text, which the Ontology Formats
    /// Renderer Suite publishes beside its serializations.
    pub fn retaining_text(mut self, retain: bool) -> Self {
        self.retain = retain;
        self
    }

    /// Whether a path names a document in an OWL structural syntax, from its
    /// extension confirmed by its first bytes.
    pub async fn reads(path: &std::path::Path) -> Result<bool> {
        let head = Head::of_file(path).await?;
        Ok(matches!(
            SourceSyntax::detect(path, &head),
            Some(SourceSyntax::Owl(_))
        ))
    }

    async fn syntax(&self) -> Result<OwlSyntax> {
        let head = Head::of_file(self.input.path()).await?;
        match SourceSyntax::detect(self.input.path(), &head) {
            Some(SourceSyntax::Owl(syntax)) => Ok(syntax),
            Some(SourceSyntax::Rdf(syntax)) => {
                anyhow::bail!(
                    "{} is {syntax}, which the RDF Collector Suite reads",
                    self.input.path().display()
                )
            },
            None => {
                anyhow::bail!(
                    "unsupported OWL format: {}",
                    self.input.path().display()
                )
            },
        }
    }

    fn reader<R: AsyncRead + Unpin + Send>(
        input: R,
        syntax: OwlSyntax,
        base: &str,
        declared: DeclaredProperties,
    ) -> Result<OwlReader<R>> {
        Ok(OwlReader::new(
            input, syntax, base, BOUNDS, declared,
        )?)
    }

    /// The document's revision: the digest of its bytes.
    async fn digest(&self) -> Result<String> {
        let file = File::open(self.input.path()).await?;
        let mut observed = HashingReader::new(file, u64::MAX);
        tokio::io::copy(&mut observed, &mut tokio::io::sink()).await?;
        Ok(observed.revision().replacen("rdf-v2:", "owl-v1:", 1))
    }

    /// The first failure the document itself causes, when it has one.
    async fn document_error(
        &self,
        syntax: OwlSyntax,
        base: &str,
        declared: DeclaredProperties,
    ) -> Result<Option<String>> {
        let file = File::open(self.input.path()).await?;
        let mut reader =
            Self::reader(BufReader::new(file), syntax, base, declared)?;
        let mut mapping = OwlToRdf::new(base);
        loop {
            match reader.next_event().await {
                Ok(Some(event)) => {
                    if let Err(error) = mapping.event(&event).await {
                        return Ok(Some(error.to_string()))
                    }
                },
                Ok(None) => return Ok(None),
                Err(error) if error.is_document_error() => {
                    return Ok(Some(error.to_string()))
                },
                Err(error) => return Err(error.into()),
            }
        }
    }
}

#[async_trait]
impl Collector for OwlFile {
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
        let syntax = self.syntax().await?;
        let oversized = Oversized::of_file(self.input.path()).await?;
        anyhow::ensure!(
            self.content || oversized.is_none(),
            "{} has more than {MAX_RDF_BYTES} bytes, the limit of one OWL \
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
        let mut issues = OwlIssues::new(&self.input);
        // A content document that cannot be read contributes nothing but
        // its issue: no statement is written before the whole document has
        // been read once.
        let file = File::open(self.input.path()).await?;
        let declared =
            DeclaredProperties::read(BufReader::new(file), syntax, BOUNDS)
                .await;
        let (declared, error) = match declared {
            Ok(declared) if self.content => {
                let error = self
                    .document_error(syntax, base.as_str(), declared.clone())
                    .await?;
                (declared, error)
            },
            Ok(declared) => (declared, None),
            Err(error) if self.content && error.is_document_error() => {
                (
                    DeclaredProperties::default(),
                    Some(error.to_string()),
                )
            },
            Err(error) => return Err(error.into()),
        };
        if let Some(error) = error {
            issues.invalid(stream, &error).await?;
            return Ok(format!("{raw_revision}:skipped"))
        }
        let file = File::open(self.input.path()).await?;
        let mut observed =
            HashingReader::new(BufReader::new(file), MAX_RDF_BYTES);
        let mut reader =
            Self::reader(&mut observed, syntax, base.as_str(), declared)?;
        let mut mapping = OwlToRdf::new(base.as_str());
        let mut contribution =
            RdfContribution::new(&self.input, &revision, self.content)?;
        while let Some(event) = reader.next_event().await? {
            for deviation in reader.take_deviations() {
                issues.deviation(stream, &deviation).await?;
            }
            if let OwlEvent::Import(import) = &event {
                issues.import(stream, import).await?;
            }
            match mapping.event(&event).await? {
                Mapped::Triples(triples) => {
                    // Every statement of the event is validated before the
                    // first is written. bounded: one axiom's statements.
                    let quads = triples
                        .iter()
                        .map(|triple| {
                            TermBridge::quad_of_triple(
                                triple,
                                GraphName::DefaultGraph,
                            )
                        })
                        .collect::<Result<Vec<_>, _>>();
                    match quads {
                        Ok(quads) => {
                            for quad in quads {
                                contribution.accept(stream, quad).await?;
                            }
                        },
                        Err(error) => {
                            issues
                                .unmapped(
                                    stream,
                                    NotMapped::Unrepresentable(
                                        error.to_string(),
                                    ),
                                )
                                .await?;
                        },
                    }
                },
                Mapped::Unmapped(unmapped) => {
                    issues.unmapped(stream, NotMapped::Owl(unmapped)).await?;
                },
            }
        }
        drop(reader);
        contribution.finish(stream).await?;
        issues.finish(stream).await?;
        if self.retain {
            RetainedText::new(
                &self.input,
                raw_revision.trim_start_matches("owl-v1:"),
            )
            .write(
                stream,
                syntax.media_type(),
                base.as_str(),
                self.content,
            )
            .await?;
        }
        anyhow::ensure!(
            raw_revision ==
                observed.revision().replacen("rdf-v2:", "owl-v1:", 1),
            "OWL source changed during collection"
        );
        Ok(revision)
    }
}
