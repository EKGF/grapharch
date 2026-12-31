//! The collector contract: one source adapter streams normalized assertions
//! into the shared GraphArch KG, never choosing publication placement.
use {
    crate::{
        diagnostic_graph::Observer,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        file_identity::IdentifiedFile,
        source_file::SourceFile,
        writer::{ContributionStream, GraphWriter},
    },
    anyhow::{Result, ensure},
    async_trait::async_trait,
    oxrdf::{NamedNode, Quad},
    std::{fmt, sync::Arc},
    tokio::task::JoinSet,
};

/// Stable ownership supplied by one specialized collector instance.
pub struct SourceIdentity<'a> {
    /// Project owning this contribution.
    pub project:   &'a str,
    /// Configured collector instance IRI.
    pub processor: &'a str,
    /// Source identity, independent of its current contents.
    pub source:    &'a str,
    /// What the source is, which every collector has to say.
    pub describes: Described,
}

/// What a collector describes. A contribution made from one file is linked to
/// that file, whichever collector makes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Described {
    /// One file on this machine, which the writer identifies.
    File(SourceFile),
    /// One file of a pinned commit, whose identifier the collector knows.
    Pinned(IdentifiedFile),
    /// Something with an address of its own, such as a file or a service on
    /// the web. The source is that address.
    Address,
    /// The project, or what GraphArch derives from several of its files.
    Project,
    /// Something that could not be read, so that nothing is known to be there.
    Unread,
    /// What this contribution already describes: it is restated.
    Restated,
}

/// What a source that cannot be read costs a build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceRole {
    /// Documented content: the source is left out and reported as a
    /// `collection-failed` quality issue; the build goes on.
    #[default]
    Content,
    /// Configuration, publication definitions or a record the publication
    /// credits: no meaningful output is possible without it.
    Definition,
}

/// The cause of a [`Collector::produce`] that could not read a source kept
/// elsewhere, such as a Git repository, that the project names. Without it
/// the website would lose pages, perhaps only because its host is down for a
/// moment. So it ends a build whatever the role of the source is, and only a
/// preview goes on.
#[derive(Debug)]
pub struct MissingSource {
    /// The source, as the project names it.
    pub source:    String,
    /// The resource that names it.
    pub reference: NamedNode,
    /// The file that describes `reference`, when a file does.
    pub file:      Option<String>,
}

impl fmt::Display for MissingSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { source, reference, file } = self;
        write!(f, "cannot read {source}, which {reference}")?;
        if let Some(file) = file {
            write!(f, " in {file}")?;
        }
        f.write_str(" names")
    }
}

/// A specialized source adapter. Implementations never choose publication
/// placement.
#[async_trait]
pub trait Collector: Send + Sync {
    /// Identify the source before attempting I/O or native syntax parsing.
    fn identity(&self) -> Result<SourceIdentity<'_>>;
    /// What the build loses when this source cannot be read. Documented
    /// content by default, so no single file can cost the rest of the site.
    fn role(&self) -> SourceRole { SourceRole::Content }
    /// Whether the statements are those of an RDF document of the project, as
    /// opposed to what GraphArch states about a source in another language.
    /// Only the first are reasoned over and checked.
    fn states_rdf(&self) -> bool { false }
    /// What a preview states in place of a [`MissingSource`].
    // bounded: a few fixed statements.
    fn in_place_of_missing(&self) -> Vec<Quad> { Vec::new() }
    /// What is known of documented content that could not be read and is left
    /// out, such as the path at which others refer to it.
    // bounded: a few fixed statements.
    fn in_place_of_unreadable(&self) -> Result<Vec<Quad>> { Ok(Vec::new()) }
    /// Stream normalized assertions and return the observed
    /// source/configuration revision.
    async fn produce(&self, output: &mut ContributionStream) -> Result<String>;
    /// Register the attempt first, so even early read/parse failures block
    /// assembly.
    async fn collect(&self, writer: &GraphWriter) -> Result<()> {
        match attempt(self, writer).await? {
            None => Ok(()),
            Some(failure) => failure.stop(writer, &self.identity()?).await,
        }
    }
}

/// Collect one source. A failure of the source itself, after which the graph
/// is still usable, is returned as a value; a failure of the graph is the
/// error.
async fn attempt<C: Collector + ?Sized>(
    collector: &C,
    writer: &GraphWriter,
) -> Result<Option<SourceFailure>> {
    let identity = collector.identity()?;
    let mut stream = writer
        .begin_pending(
            identity.project,
            identity.processor,
            identity.source,
        )
        .await?;
    let described = match stream
        .describe(identity.describes, collector.states_rdf())
        .await
    {
        Ok(described) => described,
        Err(error) => {
            stream.abort().await?;
            return Err(error);
        },
    };
    // What the collector says about a file that is not there comes first.
    let produced = collector.produce(&mut stream).await;
    match produced.and_then(|revision| described.map(|()| revision)) {
        Ok(revision) => {
            if let Err(error) = stream.set_revision(&revision).await {
                stream.abort().await?;
                return Err(error);
            }
            stream.complete().await?;
            Ok(None)
        },
        Err(error) => {
            stream.abort().await?;
            Ok(Some(SourceFailure(error)))
        },
    }
}

/// Collect one source as its role asks.
async fn collect_as_role(
    collector: &dyn Collector,
    writer: &GraphWriter,
) -> Result<()> {
    let Some(failure) = attempt(collector, writer).await? else {
        return Ok(());
    };
    let identity = collector.identity()?;
    if failure.is_missing() {
        return if writer.network().is_preview() {
            let instead = collector.in_place_of_missing();
            failure.preview(writer, &identity, instead).await
        } else {
            failure.stop(writer, &identity).await
        };
    }
    match collector.role() {
        SourceRole::Content => {
            let instead = collector.in_place_of_unreadable()?;
            failure.report(writer, &identity, instead).await
        },
        SourceRole::Definition => failure.stop(writer, &identity).await,
    }
}

/// Why one source could not be collected.
struct SourceFailure(anyhow::Error);

impl SourceFailure {
    /// Most text of a cause that one issue repeats.
    const MESSAGE_BYTES: usize = 4096;

    /// Whether the source itself could not be read.
    fn is_missing(&self) -> bool {
        self.0.downcast_ref::<MissingSource>().is_some()
    }

    fn diagnostic(source: &str, mut message: String) -> Diagnostic {
        if message.len() > Self::MESSAGE_BYTES {
            message.truncate(message.floor_char_boundary(Self::MESSAGE_BYTES));
            message.push('…');
        }
        Diagnostic::new(
            Severity::Error,
            "collection-failed",
            message,
            source,
        )
        .at(SourceLocation::file(source))
    }

    /// Leave the source out of a preview, which `instead` stands in for.
    async fn preview(
        self,
        writer: &GraphWriter,
        identity: &SourceIdentity<'_>,
        instead: Vec<Quad>,
    ) -> Result<()> {
        let mut issue = Self::diagnostic(
            identity.source,
            format!(
                "The preview goes on without this source, but a build ends \
                 here: {}",
                writer.relative(&format!("{:#}", self.0))
            ),
        );
        issue.severity = Severity::Warning;
        Self::leave_out(writer, identity, issue, instead).await
    }

    /// Leave the source out of the build: its contribution is this issue and
    /// `instead`, so nothing it states is documented and the report says why.
    async fn report(
        self,
        writer: &GraphWriter,
        identity: &SourceIdentity<'_>,
        instead: Vec<Quad>,
    ) -> Result<()> {
        let issue = Self::diagnostic(
            identity.source,
            format!(
                "This source is left out: {}",
                writer.relative(&format!("{:#}", self.0))
            ),
        );
        Self::leave_out(writer, identity, issue, instead).await
    }

    /// Contribute `issue` and `instead` in place of the source.
    async fn leave_out(
        writer: &GraphWriter,
        identity: &SourceIdentity<'_>,
        issue: Diagnostic,
        instead: Vec<Quad>,
    ) -> Result<()> {
        let revision = crate::dataset::identity("failed-source", &[
            identity.source,
            &issue.message,
        ]);
        let mut stream = writer
            .begin(
                identity.project,
                identity.processor,
                identity.source,
                revision.as_str(),
            )
            .await?;
        Observer {
            project:   identity.project,
            processor: identity.processor,
            source:    identity.source,
        }
        .contribute(
            &mut stream,
            &NamedNode::new(identity.project)?,
            issue,
        )
        .await?;
        for quad in instead {
            stream.write(quad).await?;
        }
        stream.complete().await
    }

    /// Record the failure in the graph and end the build with it.
    async fn stop(
        self,
        writer: &GraphWriter,
        identity: &SourceIdentity<'_>,
    ) -> Result<()> {
        let error = self
            .0
            .context(format!("failed to collect {}", identity.source));
        let recorded = writer
            .record_diagnostic(
                identity.project,
                identity.processor,
                identity.source,
                "collect",
                Self::diagnostic(
                    identity.source,
                    writer.relative(&format!("{error:#}")),
                ),
            )
            .await;
        Err(match recorded {
            Ok(()) => error,
            Err(record_error) => {
                error.context(format!(
                    "diagnostic recording also failed: {record_error:#}"
                ))
            },
        })
    }
}

/// A source that failed before its collector could be made. It takes the
/// place of that collector, so the failure is reported like any other.
pub struct UnreadableSource {
    project:   String,
    processor: String,
    source:    String,
    cause:     String,
}

impl UnreadableSource {
    /// The source `source` of `processor`, unreadable because of `error`.
    pub fn new(
        project: &str,
        processor: &str,
        source: &str,
        error: &anyhow::Error,
    ) -> Self {
        Self {
            project:   project.into(),
            processor: processor.into(),
            source:    source.into(),
            cause:     format!("{error:#}"),
        }
    }
}

#[async_trait]
impl Collector for UnreadableSource {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.source,
            describes: Described::Unread,
        })
    }

    async fn produce(&self, _: &mut ContributionStream) -> Result<String> {
        anyhow::bail!("{}", self.cause)
    }
}

/// Schedule a lazy collector iterator with bounded concurrency. Content errors
/// inside a source are quality issues the collector records itself. A
/// collector that fails could not produce its source at all: for
/// [`SourceRole::Content`] that is one more quality issue and the others go
/// on, for [`SourceRole::Definition`] it is the error of the build.
pub async fn collect_all(
    work: impl IntoIterator<Item = Arc<dyn Collector>>,
    writer: &GraphWriter,
    concurrency: usize,
) -> Result<()> {
    ensure!(
        concurrency > 0,
        "collector concurrency must be positive"
    );
    let mut tasks = JoinSet::new();
    for collector in work {
        if tasks.len() == concurrency {
            tasks
                .join_next()
                .await
                .ok_or_else(|| anyhow::anyhow!("collector task missing"))???;
        }
        let writer = writer.clone();
        tasks.spawn(async move { collect_as_role(&*collector, &writer).await });
    }
    while let Some(result) = tasks.join_next().await {
        result??;
    }
    Ok(())
}

#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod tests;
