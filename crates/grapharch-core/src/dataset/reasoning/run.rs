//! One run over one graph.
use {
    super::{
        facts::InferredFacts,
        premises::Premises,
        resources::{FreeAtStart, OutOfResources, Shortage},
        stage::PROCESSOR,
    },
    crate::{
        dataset::{Attempt, Dataset, Stage, identity, original_graph},
        namespace::term,
    },
    anyhow::{Context, Result, bail},
    inference_engine::{
        engine::{Engine, RuleSet, RunEnd},
        reasoning::{ExecutionProfile, Reasoner, RuleBlock, RunLimits},
    },
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    serde::Serialize,
    std::num::{NonZeroU32, NonZeroU64},
    tokio_util::sync::CancellationToken,
};

/// What a completed run found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ReasoningReport {
    /// The facts that follow and are not stated.
    pub inferred: u64,
}

/// What the facts of a run depend on: the statements, the rules and the
/// engine. What the machine has is no part of it, so every machine writes
/// the same.
struct Derivation<'a> {
    snapshot:  &'a NamedNode,
    selected:  &'a GraphName,
    engine:    &'static str,
    catalogue: &'static str,
    rules:     String,
    revision:  NamedNode,
}

impl<'a> Derivation<'a> {
    const PROFILE: ExecutionProfile = ExecutionProfile::RdfsSubclass;

    fn new(snapshot: &'a NamedNode, selected: &'a GraphName) -> Result<Self> {
        // It only tells the versions here; the limits are not used.
        let reasoner = Reasoner::new(
            Self::PROFILE,
            RunLimits::new(NonZeroU32::MAX, NonZeroU64::MAX, NonZeroU64::MAX),
        );
        let engine = reasoner.implementation_version();
        let catalogue = reasoner.rule_catalogue();
        let rules = serde_json::to_string(Self::PROFILE.rules())?;
        let revision = identity("reason-revision", &[
            snapshot.as_str(),
            original_graph(selected).value(),
            Self::PROFILE.name(),
            &Self::PROFILE.revision().to_string(),
            engine,
            catalogue,
            &rules,
        ]);
        Ok(Self {
            snapshot,
            selected,
            engine,
            catalogue,
            rules,
            revision,
        })
    }

    /// The record of this run. It has the same size for any number of facts.
    fn provenance(&self) -> Vec<Quad> {
        let graph = identity("reason-provenance", &[self.revision.as_str()]);
        let text = |value: &str| Literal::new_simple_literal(value);
        let record: [(NamedNode, Term); 7] = [
            (
                NamedNode::new_unchecked(
                    "http://www.w3.org/ns/prov#wasDerivedFrom",
                ),
                self.snapshot.clone().into(),
            ),
            (
                term("reasonProfile"),
                text(Self::PROFILE.name()).into(),
            ),
            (
                term("reasonProfileRevision"),
                Literal::from(Self::PROFILE.revision()).into(),
            ),
            (term("reasonEngine"), text(self.engine).into()),
            (
                term("reasonRuleCatalogue"),
                text(self.catalogue).into(),
            ),
            (
                term("reasonRuleSelection"),
                text(&self.rules).into(),
            ),
            (
                term("reasonSelectedGraph"),
                original_graph(self.selected).into(),
            ),
        ];
        record
            .into_iter()
            .map(|(predicate, value)| {
                Quad::new(
                    self.revision.clone(),
                    predicate,
                    value,
                    graph.clone(),
                )
            })
            .collect()
    }
}

impl Dataset {
    /// Infer what follows in one original logical graph from its subclass
    /// assertions: the superclasses of superclasses, and the types of
    /// instances. There is no implicit union with other graphs.
    ///
    /// It starts from the collected assertions, never from earlier
    /// inference. A run that is cancelled, fails, or finds the collected
    /// input changed publishes nothing, and neither does one for which the
    /// machine has too little memory and disk space.
    pub async fn reason_subclasses(
        &self,
        project: &str,
        graph: GraphName,
        cancellation: CancellationToken,
    ) -> Result<ReasoningReport> {
        let snapshot = self.snapshot_collected_for(project).await?;
        let derivation = Derivation::new(&snapshot, &graph)?;
        let attempt = self
            .begin_stage(
                project,
                PROCESSOR,
                original_graph(&graph).value(),
                derivation.revision.as_str(),
                Stage::Reason,
            )
            .await?;
        let result = async {
            attempt.bind_reason_input(&snapshot, project).await?;
            let report = tokio::select! {
                biased;
                () = cancellation.cancelled() => bail!("reasoning cancelled"),
                report = self.derive(&attempt, &derivation) => report?,
            };
            attempt.push(derivation.provenance()).await?;
            Ok(report)
        }
        .await;
        publish(attempt, result, cancellation).await
    }

    /// Run the engine over the selected graph and store what it infers.
    async fn derive(
        &self,
        attempt: &Attempt,
        derivation: &Derivation<'_>,
    ) -> Result<ReasoningReport> {
        let resources = self.reasoning.resources();
        let memory = resources.machine.memory();
        let free = FreeAtStart {
            memory: memory.map(|memory| memory.free),
            disk:   resources.machine.temporary_disk(),
        };
        let mut engine = Engine::new()
            .rule_sets([RuleSet::Block(RuleBlock::RdfsSubclass)])
            .scratch(resources.scratch.clone());
        if let Some(memory) = memory {
            engine = engine.memory(memory.for_engine());
        }
        let premises =
            Premises::of(self, derivation.snapshot, derivation.selected)
                .await?;
        let mut facts =
            InferredFacts::new(attempt, derivation.selected, resources);
        let end = engine.run(premises, &mut facts).await;
        if let Some(shortage) = Shortage::behind(&end) {
            let found = facts.found();
            return Err(OutOfResources { shortage, found, free }.into());
        }
        match end.context("the engine failed")? {
            RunEnd::Complete(_) => {
                Ok(ReasoningReport { inferred: facts.finish().await? })
            },
            RunEnd::Limit(limit, _) => {
                bail!("a statement is over the {limit:?} limit of the engine")
            },
        }
    }
}

/// Publish the facts of a completed run, and discard those of another one.
async fn publish(
    attempt: Attempt,
    result: Result<ReasoningReport>,
    cancellation: CancellationToken,
) -> Result<ReasoningReport> {
    let result = match result {
        Ok(report) => {
            attempt
                .clone()
                .complete_cancellable(cancellation)
                .await
                .map(|()| report)
        },
        Err(failure) => Err(failure),
    };
    if result.is_err() {
        attempt
            .abort()
            .await
            .context("aborting a failed reasoning run")?;
    }
    result
}
