//! Exact-revision publication. GraphArch definitions come from a verified
//! controlling revision; only content comes from the designated commit, so a
//! designated branch never needs, and cannot supply, GraphArch configuration.
use {
    crate::registry::{collectors::pinned, documentors::DocumentorUse},
    anyhow::{Context, Result, ensure},
    grapharch_collectors_git::git::{CommittedDefinitions, RepositoryScan},
    grapharch_core::{
        dataset::Dataset,
        documentor::Documentor,
        documentor_kind::DocumentorKind,
        resolved_plan::ResolvedPlan,
        view::RevisionView,
        writer::GraphWriter,
    },
    grapharch_documentors_metadata::{
        NativeMetadataDocumentor,
        ScopeInclusionDocumentor,
    },
    grapharch_documentors_vocabulary::VocabularyReferenceDocumentor,
    grapharch_known_vocabularies::Registry,
    grapharch_planner::{assembly::Assembler, plan::TargetPlanner},
    oxrdf::NamedNode,
};

mod location;
mod selection;
mod trust;
use grapharch_core::publication_url::PublicationUrl;
pub use selection::TargetSelection;

/// Processor of the controlling definitions contribution.
pub const DEFINITIONS_PROCESSOR: &str = "urn:grapharch:publication-definitions";
const COLLECTOR_CONCURRENCY: usize = 4;

/// Everything one revision build reads: one exact content tree and one
/// verified definitions file, both bound to the same project.
pub struct RevisionInputs {
    /// Content pinned at the designated commit; read as data only.
    pub content:         RepositoryScan,
    /// Definitions pinned at the controlling commit.
    pub definitions:     CommittedDefinitions,
    /// Project defined by the controlling definitions.
    pub project:         NamedNode,
    /// Targets to resolve.
    pub targets:         TargetSelection,
    /// Deployed URL of the build output; each selected target's version
    /// derives from it.
    pub publication_url: PublicationUrl,
    /// The deployed directory of each target that is not published at its
    /// destination beneath `publication_url`. Such a target may state its
    /// `ga:thisVersion`, which then stays.
    // bounded: the project's targets.
    pub places: Vec<(NamedNode, PublicationUrl)>,
    /// Edition of this build, naming its PDF editions; required when a
    /// selected target renders a PDF.
    pub edition:         Option<grapharch_core::pdf_name::Edition>,
    /// The network access of the build.
    pub network:         grapharch_core::network::Network,
}

/// Collect content through the configured collectors, generate configured
/// documentation, assemble one revision and resolve the selected targets.
pub async fn collect(
    inputs: RevisionInputs,
) -> Result<(Dataset, Vec<ResolvedPlan>)> {
    ensure!(
        inputs.content.project() == inputs.project.as_str() &&
            inputs.definitions.project() == inputs.project.as_str(),
        "content and definitions must be pinned for project {}",
        inputs.project
    );
    let dataset = Dataset::memory()?.with_network(inputs.network.clone());
    let (writer, worker) =
        GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
    let result = Build {
        inputs:  &inputs,
        dataset: &dataset,
        writer:  &writer,
    }
    .run()
    .await;
    drop(writer);
    worker.await??;
    Ok((dataset, result?))
}

struct Build<'a> {
    inputs:  &'a RevisionInputs,
    dataset: &'a Dataset,
    writer:  &'a GraphWriter,
}

impl Build<'_> {
    async fn run(&self) -> Result<Vec<ResolvedPlan>> {
        let project = &self.inputs.project;
        self.inputs.content.provenance.collect(self.writer).await?;
        self.inputs
            .definitions
            .provenance()
            .collect(self.writer)
            .await?;
        self.inputs
            .definitions
            .blob()
            .rdf_collector(DEFINITIONS_PROCESSOR, false)?
            .collect(self.writer)
            .await?;
        let definitions = RevisionView::new(
            self.dataset.clone(),
            self.dataset
                .snapshot_for_processor(project.as_str(), DEFINITIONS_PROCESSOR)
                .await?,
        );
        ensure!(
            definitions.has_type(project, "Project").await?,
            "definitions {} at {} do not declare {project} as a ga:Project",
            self.inputs.definitions.path(),
            self.inputs.definitions.commit()
        );
        definitions.require_declared_terms().await?;
        let targets =
            self.inputs.targets.resolve(&definitions, project).await?;
        pinned::collect(
            &self.inputs.content,
            &definitions,
            project,
            self.writer,
            COLLECTOR_CONCURRENCY,
        )
        .await?;
        let collected = self.dataset.snapshot_for(project.as_str()).await?;
        trust::reject_content_definitions(
            self.dataset,
            &definitions,
            &collected,
        )
        .await?;
        ScopeInclusionDocumentor::new(self.dataset, &definitions, project)
            .document(self.writer)
            .await?;
        self.document(&definitions).await?;
        NativeMetadataDocumentor::new(self.dataset, &definitions, project)
            .document(self.writer)
            .await?;
        location::derive(
            &definitions,
            project,
            &targets,
            (&self.inputs.publication_url, &self.inputs.places),
            self.inputs.edition.as_ref(),
            self.writer,
        )
        .await?;
        for target in &targets {
            if definitions.renderer(target).await? ==
                grapharch_core::definitions::Renderer::Website
            {
                super::website::bind(
                    self.dataset,
                    self.writer,
                    project.as_str(),
                    target.as_str(),
                )
                .await?;
            }
        }
        let revision = Assembler::new(self.dataset.clone())
            .assemble(project.as_str())
            .await?;
        let planner = TargetPlanner::new(self.dataset.clone(), revision);
        let mut plans = Vec::with_capacity(targets.len());
        for target in &targets {
            plans.push(
                planner
                    .resolve(project.as_str(), target, self.writer)
                    .await?,
            );
        }
        Ok(plans)
    }

    /// Run the project's configured documentor uses, read from the
    /// definitions only.
    async fn document(&self, definitions: &RevisionView) -> Result<()> {
        let project = &self.inputs.project;
        let pages = Registry::official_targets().await?;
        for DocumentorUse { processor, kind } in
            DocumentorUse::configured(definitions, project).await?
        {
            ensure!(
                kind == DocumentorKind::VocabularyReference,
                "documentor {processor} uses {kind:?}, which a revision build \
                 does not run"
            );
            VocabularyReferenceDocumentor::new(
                self.dataset.clone(),
                definitions.clone(),
                project,
                processor.clone(),
            )
            .await?
            .with_property_links(pages.clone())
            .document(self.writer)
            .await
            .with_context(|| format!("documentor {processor}"))?;
        }
        Ok(())
    }
}
