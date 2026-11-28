use {
    super::{Adapter, Dataset, error, identity, original_graph, term},
    crate::publication::dataset::Stage,
    anyhow::{Context, Result, ensure},
    inference_engine::reasoning::{
        ExecutionProfile,
        Reasoner,
        RunLimits,
        RunReport,
        TripleCursor,
        TripleSource,
    },
    oxrdf::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term},
    std::num::NonZeroU64,
    tokio_util::sync::CancellationToken,
};

/// Explicit single-logical-graph scope and finite execution/scratch budgets.
#[derive(Clone)]
pub struct ReasoningConfig {
    graph:         GraphName,
    limits:        RunLimits,
    scratch_bytes: NonZeroU64,
}
impl ReasoningConfig {
    /// Select exactly one original logical graph; no implicit union or imports.
    pub fn new(
        graph: GraphName,
        limits: RunLimits,
        scratch_bytes: NonZeroU64,
    ) -> Self {
        Self { graph, limits, scratch_bytes }
    }
}

impl Dataset {
    /// Execute only RDFS subclass transitivity and inherited type membership.
    ///
    /// Recomputes from immutable collected assertions, never earlier inference.
    /// Cancellation, budgets, storage failure or changed input abort
    /// publication.
    pub async fn reason_subclasses(
        &self,
        project: &str,
        config: ReasoningConfig,
        cancellation: CancellationToken,
    ) -> Result<RunReport> {
        let profile = ExecutionProfile::RdfsSubclass;
        let snapshot = self.snapshot_collected_for(project).await?;
        let selected = original_graph(&config.graph).value().to_owned();
        let limits = serde_json::to_string(&config.limits)?;
        let reasoner = Reasoner::new(profile, config.limits);
        let engine = reasoner.implementation_version();
        let catalogue = reasoner.rule_catalogue();
        let rules = serde_json::to_string(profile.rules())?;
        let revision = identity("reason-revision", &[
            snapshot.as_str(),
            &selected,
            profile.name(),
            &profile.revision().to_string(),
            engine,
            catalogue,
            &rules,
            &limits,
            &config.scratch_bytes.to_string(),
        ]);
        let attempt = self
            .begin_stage(
                project,
                "urn:grapharch:reason:rdfs-subclass",
                &selected,
                revision.as_str(),
                Stage::Reason,
            )
            .await?;
        if let Err(error) = attempt.bind_reason_input(&snapshot, project).await
        {
            attempt.abort().await?;
            return Err(error);
        }
        let adapter = Adapter::configured(
            self.clone(),
            snapshot.clone(),
            config.graph.clone(),
            config.scratch_bytes.get(),
            cancellation.clone(),
        )
        .await;
        let mut adapter = match adapter {
            Ok(adapter) => adapter,
            Err(error) => {
                attempt.abort().await?;
                return Err(error.into());
            },
        };
        let result: Result<RunReport> = async {
            let report = reasoner.run(&mut adapter).await?;
            let round = super::Round {
                dataset:       self.clone(),
                graph:         adapter.graph.clone(),
                watermark:     adapter.ordinal,
                inferred_only: true,
                cancellation:  cancellation.clone(),
            };
            let mut rows = round.scan([None, None, None]).await?;
            while let Some([subject, predicate, object]) = rows.next().await? {
                let subject: NamedOrBlankNode = match subject {
                    Term::NamedNode(value) => value.into(),
                    Term::BlankNode(value) => value.into(),
                    _ => {
                        anyhow::bail!(
                            "subclass profile derived a non-RDF subject"
                        )
                    },
                };
                let Term::NamedNode(predicate) = predicate else {
                    anyhow::bail!(
                        "subclass profile derived a non-IRI predicate"
                    );
                };
                // bounded: one standard RDF consequence per write.
                attempt
                    .push(vec![Quad::new(
                        subject,
                        predicate,
                        object,
                        config.graph.clone(),
                    )])
                    .await?;
            }
            let provenance =
                identity("reason-provenance", &[revision.as_str()]);
            // bounded: finite execution identity metadata, independent of fact
            // count.
            attempt
                .push(vec![
                    Quad::new(
                        revision.clone(),
                        NamedNode::new_unchecked(
                            "http://www.w3.org/ns/prov#wasDerivedFrom",
                        ),
                        snapshot.clone(),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonProfile"),
                        Literal::new_simple_literal(profile.name()),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonProfileRevision"),
                        Literal::from(profile.revision()),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonEngine"),
                        Literal::new_simple_literal(engine),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonRuleCatalogue"),
                        Literal::new_simple_literal(catalogue),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonRuleSelection"),
                        Literal::new_simple_literal(&rules),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonConfiguration"),
                        Literal::new_simple_literal(&limits),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonSelectedGraph"),
                        original_graph(&config.graph),
                        provenance.clone(),
                    ),
                    Quad::new(
                        revision.clone(),
                        term("reasonScratchBytes"),
                        Literal::from(config.scratch_bytes.get()),
                        provenance.clone(),
                    ),
                ])
                .await?;
            super::evidence::retain(
                &adapter,
                &attempt,
                &revision,
                &provenance,
                &config.graph,
            )
            .await?;
            ensure!(
                !cancellation.is_cancelled(),
                "reasoning cancelled before publication"
            );
            Ok(report)
        }
        .await;
        finish_attempt(attempt, result, adapter.discard(), cancellation).await
    }
}

pub(super) async fn finish_attempt(
    attempt: super::super::Attempt,
    result: Result<RunReport>,
    cleanup: impl std::future::Future<Output = std::io::Result<()>>,
    cancellation: CancellationToken,
) -> Result<RunReport> {
    let cleanup = cleanup
        .await
        .map_err(error)
        .context("reasoning scratch cleanup failed");
    let result = match (result, cleanup) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(failure), Ok(())) | (Ok(_), Err(failure)) => Err(failure),
        (Err(failure), Err(cleanup)) => {
            Err(failure.context(format!("{cleanup:#}")))
        },
    };
    let report = match result {
        Ok(report) => report,
        Err(failure) => {
            attempt
                .abort()
                .await
                .context("aborting failed reasoning attempt")?;
            return Err(failure);
        },
    };
    if let Err(failure) =
        attempt.clone().complete_cancellable(cancellation).await
    {
        attempt
            .abort()
            .await
            .context("aborting rejected reasoning promotion")?;
        return Err(failure);
    }
    Ok(report)
}
