//! The collector contract: one source adapter streams normalized assertions
//! into the shared GraphArch KG, never choosing publication placement.
use {
    crate::publication::core::writer::{ContributionStream, GraphWriter},
    anyhow::{Result, ensure},
    async_trait::async_trait,
    std::sync::Arc,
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
}

/// A specialized source adapter. Implementations never choose publication
/// placement.
#[async_trait]
pub trait Collector: Send + Sync {
    /// Identify the source before attempting I/O or native syntax parsing.
    fn identity(&self) -> Result<SourceIdentity<'_>>;
    /// Stream normalized assertions and return the observed
    /// source/configuration revision.
    async fn produce(&self, output: &mut ContributionStream) -> Result<String>;
    /// Register the attempt first, so even early read/parse failures block
    /// assembly.
    async fn collect(&self, writer: &GraphWriter) -> Result<()> {
        let identity = self.identity()?;
        let mut stream = writer
            .begin_pending(
                identity.project,
                identity.processor,
                identity.source,
            )
            .await?;
        let revision = match self.produce(&mut stream).await {
            Ok(revision) => revision,
            Err(error) => {
                let error = error
                    .context(format!("failed to collect {}", identity.source));
                stream.abort().await?;
                let diagnostic =
                    crate::publication::core::diagnostics::Diagnostic::new(
                        crate::publication::core::diagnostics::Severity::Error,
                        "collection-failed",
                        format!("{error:#}"),
                        identity.source,
                    );
                if let Err(record_error) = writer
                    .record_diagnostic(
                        identity.project,
                        identity.processor,
                        identity.source,
                        "collect",
                        diagnostic,
                    )
                    .await
                {
                    return Err(error.context(format!(
                        "diagnostic recording also failed: {record_error:#}"
                    )));
                }
                return Err(error);
            },
        };
        if let Err(error) = stream.set_revision(&revision).await {
            stream.abort().await?;
            return Err(error);
        }
        stream.complete().await
    }
}

/// Schedule a lazy collector iterator with bounded concurrency. A collector
/// that fails could not produce its source at all; content errors inside a
/// source are quality issues the collector records itself.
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
        tasks.spawn(async move { collector.collect(&writer).await });
    }
    while let Some(result) = tasks.join_next().await {
        result??;
    }
    Ok(())
}
