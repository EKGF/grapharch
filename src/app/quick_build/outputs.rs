//! The outputs of one documentation graph of a build, handed to the output
//! planner with what only the build knows: which targets are published
//! within a website, and where.
use {
    super::{definitions::DefinedPublication, targets::CollectedTargets},
    anyhow::Result,
    grapharch_core::{
        build_policy::BuildPolicy,
        dataset::Dataset,
        pdf_name::Edition,
        resolved_plan::ResolvedPlan,
        writer::GraphWriter,
    },
    grapharch_planner::outputs::{OutputPlan, PlannedOutput, PublishedTarget},
    oxrdf::NamedNode,
};

/// The outputs that one collection publishes.
pub(super) struct BuildOutputs {
    project: NamedNode,
    policy:  BuildPolicy,
    edition: Edition,
    // bounded: each target's outputs.
    outputs: Vec<PlannedOutput>,
}

impl BuildOutputs {
    /// The inferred website, with the specifications that publication
    /// definitions declare for it.
    pub(super) async fn inferred(
        dataset: &Dataset,
        plan: &ResolvedPlan,
        specifications: Option<&DefinedPublication>,
        policy: BuildPolicy,
        edition: &Edition,
    ) -> Result<Self> {
        let site = PublishedTarget::of_plan(dataset, plan).await?.inferred();
        let mut outputs = Self::of(&site, policy, edition);
        outputs.add(&site, edition).await?;
        for placed in specifications
            .iter()
            .flat_map(|specifications| &specifications.builds)
        {
            // One dataset at a time: these targets go before the next build's.
            for target in placed.outputs(&site).await? {
                outputs.add(&target, &placed.build.edition).await?;
            }
        }
        Ok(outputs)
    }

    /// Declared targets, with the specifications a website hosts.
    pub(super) async fn declared(
        collected: &CollectedTargets,
        policy: BuildPolicy,
        edition: &Edition,
    ) -> Result<Option<Self>> {
        let mut outputs: Option<Self> = None;
        // Only a website, which is published alone, hosts specifications.
        for (_, plan) in &collected.plans {
            let target =
                PublishedTarget::of_plan(&collected.dataset, plan).await?;
            let first = outputs.is_none();
            let outputs = outputs
                .get_or_insert_with(|| Self::of(&target, policy, edition));
            outputs.add(&target, edition).await?;
            if first {
                for hosted in &collected.hosted {
                    outputs
                        .add(&target.hosting(&hosted.iri).await?, edition)
                        .await?;
                }
            }
        }
        Ok(outputs)
    }

    /// No outputs yet, of the project of `first`.
    fn of(
        first: &PublishedTarget,
        policy: BuildPolicy,
        edition: &Edition,
    ) -> Self {
        Self {
            project: first.project().clone(),
            policy,
            edition: edition.clone(),
            outputs: Vec::new(),
        }
    }

    /// Plan the outputs of `target`. A lenient build leaves out a target that
    /// cannot be planned: rendering fails for the same reason, reports it,
    /// and still publishes the other targets.
    async fn add(
        &mut self,
        target: &PublishedTarget,
        edition: &Edition,
    ) -> Result<()> {
        match target.outputs(edition).await {
            Ok(planned) => {
                self.outputs.extend(
                    planned
                        .into_iter()
                        .map(|output| output.of_edition(edition.clone())),
                );
            },
            Err(error) if self.policy == BuildPolicy::Lenient => {
                tracing::warn!(
                    code = "output-not-planned",
                    directory = target.directory().as_str(),
                    "the output plan leaves out a target: {error:#}"
                );
            },
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Record the plan in `dataset`, the graph of the first target.
    pub(super) async fn record(self, dataset: &Dataset) -> Result<()> {
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let result = OutputPlan::new(self.edition, self.outputs)
            .record(&self.project, &writer)
            .await;
        drop(writer);
        worker.await??;
        result
    }
}
