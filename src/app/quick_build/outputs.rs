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
    grapharch_planner::outputs::{OutputPlan, PublishedTarget},
};

/// The targets that one collection publishes.
pub(super) struct BuildOutputs {
    // bounded: the declared targets.
    targets: Vec<PublishedTarget>,
}

impl BuildOutputs {
    /// The inferred website, with the specifications that publication
    /// definitions declare for it.
    pub(super) async fn inferred(
        dataset: &Dataset,
        plan: &ResolvedPlan,
        specifications: Option<&DefinedPublication>,
    ) -> Result<Self> {
        let site = PublishedTarget::of_plan(dataset, plan).await?.inferred();
        let mut targets = vec![site.clone()];
        for placed in specifications
            .iter()
            .flat_map(|specifications| &specifications.builds)
        {
            targets.extend(placed.outputs(&site).await?);
        }
        Ok(Self { targets })
    }

    /// Declared targets, with the specifications a website hosts.
    pub(super) async fn declared(collected: &CollectedTargets) -> Result<Self> {
        let mut targets = Vec::new();
        for (_, plan) in &collected.plans {
            targets.push(
                PublishedTarget::of_plan(&collected.dataset, plan).await?,
            );
        }
        // Only a website, which is published alone, hosts specifications.
        if let Some(site) = targets.first().cloned() {
            for hosted in &collected.hosted {
                targets.push(site.hosting(&hosted.iri).await?);
            }
        }
        Ok(Self { targets })
    }

    /// Record the plan in `dataset`, the graph of the first target. A lenient
    /// build leaves out a target that cannot be planned: rendering fails for
    /// the same reason, reports it, and still publishes the other targets.
    pub(super) async fn record(
        &self,
        dataset: &Dataset,
        policy: BuildPolicy,
    ) -> Result<()> {
        let Some(first) = self.targets.first() else {
            return Ok(());
        };
        let mut outputs = Vec::new(); // bounded: the plan's.
        for target in &self.targets {
            match target.outputs(&Edition::Default).await {
                Ok(planned) => outputs.extend(planned),
                Err(error) if policy == BuildPolicy::Lenient => {
                    tracing::warn!(
                        code = "output-not-planned",
                        directory = target.directory().as_str(),
                        "the output plan leaves out a target: {error:#}"
                    );
                },
                Err(error) => return Err(error),
            }
        }
        let (writer, worker) =
            GraphWriter::spawn(dataset.clone(), 8, 4 * 1024 * 1024)?;
        let result = OutputPlan::new(outputs)
            .record(first.project(), &writer)
            .await;
        drop(writer);
        worker.await??;
        result
    }
}
