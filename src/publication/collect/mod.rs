//! Small source adapters that normalize authored content and native hints to
//! RDF.

mod abbreviations;
pub(crate) mod adr;
mod anchors;
mod authored;
pub(crate) mod authored_use_cases;
mod badge_images;
mod badges;
mod blank_nodes;
pub(crate) mod configured;
pub mod configured_git;
pub(crate) mod data_file;
pub(crate) mod data_schema;
mod diagram_bindings;
mod endpoint;
mod figures;
pub(crate) mod fletcher;
pub mod git;
mod hashing_reader;
mod http_rdf;
mod image;
mod includes;
pub(crate) mod kind;
mod local_image;
mod markdown_images;
mod markdown_structure;
mod material_blocks;
pub(crate) mod mdbook;
pub(crate) mod mkdocs;
mod module_hints;
pub(crate) mod page;
mod page_presentation;
mod page_regions;
mod pages_navigation;
pub(crate) mod people;
pub mod plantuml;
pub(crate) use diagram_bindings::bindings as diagram_bindings;
mod preamble;
pub(crate) mod published_artifact;
pub(crate) mod python;
mod rdf;
mod reference_facts;
mod repository_publications;
mod repository_sections;
pub(crate) mod semantic_images;
mod source;
pub(crate) mod source_checkout;
mod tabular;
mod text_asset;
mod w3c;

use {
    super::writer::{ContributionStream, GraphWriter},
    anyhow::{Result, ensure},
    async_trait::async_trait,
    std::sync::Arc,
    tokio::task::JoinSet,
};
pub(crate) use {
    authored::{GeneratedPage, RepositoryInput},
    image::ImageAsset,
    markdown_images::{cached_http_image, default_http_image_factory},
    source::MAX_RDF_BYTES,
};
pub use {
    authored::{MarkdownFile, SparqlFile},
    endpoint::{SparqlEndpointSource, SparqlSourceConfig},
    http_rdf::RdfUrl,
    image::HttpImage,
    local_image::LocalImageFile,
    markdown_images::{
        AssetCollectorFactory,
        HttpImageRequest,
        http_image_collectors,
        http_image_collectors_in,
        http_image_collectors_with_factory,
    },
    preamble::HtmlPreambleFile,
    rdf::RdfFile,
    tabular::TabularFile,
    text_asset::TextAssetFile,
    w3c::W3cSpecificationFile,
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
                let diagnostic = super::diagnostics::Diagnostic {
                    severity:        super::diagnostics::Severity::Error,
                    code:            "collection-failed".into(),
                    message:         format!("{error:#}"),
                    reference:       identity.source.into(),
                    source_fragment: None,
                };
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

/// Completed independent work and retained errors from a collector batch.
pub struct CollectionReport {
    /// Successfully completed inputs.
    pub completed: usize,
    /// Errors that prevent a clean project build.
    pub errors:    Vec<super::diagnostics::Diagnostic>,
}

/// Schedule a lazy collector iterator with bounded concurrency, failing fast.
pub async fn collect_all(
    work: impl IntoIterator<Item = Arc<dyn Collector>>,
    writer: &GraphWriter,
    concurrency: usize,
) -> Result<()> {
    collect_all_with_mode(
        work,
        writer,
        concurrency,
        super::diagnostics::FailureMode::FailFast,
    )
    .await?;
    Ok(())
}

/// Continue independent inputs only when explicitly requested. Failed inputs
/// still block assembly; errors are recorded as KG documentation fragments.
pub async fn collect_all_with_mode(
    work: impl IntoIterator<Item = Arc<dyn Collector>>,
    writer: &GraphWriter,
    concurrency: usize,
    mode: super::diagnostics::FailureMode,
) -> Result<CollectionReport> {
    ensure!(
        concurrency > 0,
        "collector concurrency must be positive"
    );
    let mut tasks = JoinSet::new();
    let mut report = CollectionReport { completed: 0, errors: Vec::new() };
    for collector in work {
        if tasks.len() == concurrency {
            outcome(
                tasks.join_next().await.ok_or_else(|| {
                    anyhow::anyhow!("collector task missing")
                })??,
                mode,
                &mut report,
            )?;
        }
        let writer = writer.clone();
        tasks.spawn(async move { collector.collect(&writer).await });
    }
    while let Some(result) = tasks.join_next().await {
        outcome(result?, mode, &mut report)?;
    }
    Ok(report)
}

fn outcome(
    result: Result<()>,
    mode: super::diagnostics::FailureMode,
    report: &mut CollectionReport,
) -> Result<()> {
    match result {
        Ok(()) => report.completed += 1,
        Err(error) if mode == super::diagnostics::FailureMode::FailFast => {
            return Err(error)
        },
        Err(error) => {
            ensure!(
                report.errors.len() < 1024,
                "collector diagnostic budget exceeded"
            );
            report.errors.push(super::diagnostics::Diagnostic {
                severity:        super::diagnostics::Severity::Error,
                code:            "collection-failed".into(),
                message:         format!("{error:#}"),
                reference:       String::new(),
                source_fragment: None,
            });
        },
    }
    Ok(())
}

mod image_fragments;
mod image_source;
mod image_variants;

mod inline_icons;
