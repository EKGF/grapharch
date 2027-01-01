//! One full run over the RDF of a project.
use {
    super::{
        super::{
            facts::InferredFacts,
            resources::{FreeAtStart, OutOfResources, Shortage},
        },
        findings::{self, Findings},
        input::{RdfSources, StatedRdf},
        issue,
        places,
        sink::Results,
    },
    crate::{
        dataset::{
            Attempt,
            CONTROL,
            Dataset,
            MAX_CHUNK_BYTES,
            MAX_CHUNK_QUADS,
            Stage,
        },
        diagnostics::Diagnostic,
        namespace::term,
        view::RevisionView,
    },
    anyhow::{Context, Result, bail},
    grapharch_rdf_io::rdf::TermBridge,
    inference_engine::{
        engine::{Engine, RunCounts, RunEnd},
        reasoning::{ExecutionProfile, Reasoner, RunLimits},
    },
    iri_rfc3987::Iri,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::num::{NonZeroU32, NonZeroU64},
};

/// Owns the derived facts and the engine's report.
pub(super) const FACTS: &str = "urn:grapharch:infer";
/// Owns the quality issues of a run.
const FINDINGS: &str = "urn:grapharch:infer-findings";
/// What GraphArch makes of a run. Raise it when the same results have to be
/// written in another way.
const FORMAT: &str = "full-inference-v2";

/// The engine that decides what follows.
fn engine_version() -> &'static str {
    // It only tells the version here; the limits are not used.
    Reasoner::new(
        ExecutionProfile::RdfsSubclass,
        RunLimits::new(NonZeroU32::MAX, NonZeroU64::MAX, NonZeroU64::MAX),
    )
    .implementation_version()
}

impl Dataset {
    /// Derive everything that follows from the RDF sources of `project`,
    /// and find everything that is wrong with them.
    ///
    /// A project whose sources state the same as in the last run is not
    /// reasoned over again. A run that does not end is a quality issue.
    pub async fn infer(&self, project: &str) -> Result<()> {
        let id = NamedNode::new(project)?;
        let sources = RdfSources::of(self, &id).await?;
        if sources.0.is_empty() || self.is_inference_off(&id).await? {
            self.remove(project, FACTS, project).await?;
            return self.remove(project, FINDINGS, project).await;
        }
        let revision = sources.revision(&format!(
            "{FORMAT} inference-engine {}",
            engine_version()
        ));
        if self
            .is_current(
                Stage::Document,
                project,
                FINDINGS,
                project,
                revision.as_str(),
            )
            .await?
        {
            return Ok(());
        }
        let mut clock = crate::stage_clock::StageClock::start();
        let issues = match self.infer_from(&id, &sources, &revision).await {
            Ok(issues) => issues,
            Err(failure) => {
                self.remove(project, FACTS, project).await?;
                vec![issue::unfinished(&id, &failure)] // bounded: one.
            },
        };
        let attempt = self
            .begin_stage(
                project,
                FINDINGS,
                project,
                revision.as_str(),
                Stage::Document,
            )
            .await?;
        // The machine decides whether a run ends, so the same input can give
        // another issue.
        let written =
            async { push(&attempt, findings::results(&id, &issues)?).await }
                .await;
        if let Err(failure) = written {
            attempt.abort().await?;
            return Err(failure);
        }
        attempt.complete().await?;
        clock.lap("infer");
        Ok(())
    }

    /// Store what the engine derives, and return what it finds.
    async fn infer_from(
        &self,
        project: &NamedNode,
        sources: &RdfSources,
        revision: &NamedNode,
    ) -> Result<Vec<Diagnostic>> {
        let attempt = self
            .begin_stage(
                project.as_str(),
                FACTS,
                project.as_str(),
                revision.as_str(),
                Stage::Infer,
            )
            .await?;
        let mut findings =
            match self.derive_all(&attempt, sources, revision).await {
                Ok(findings) => findings,
                Err(failure) => {
                    attempt.abort().await?;
                    return Err(failure);
                },
            };
        attempt.complete().await?;
        places::locate(self, sources, &mut findings.kept).await?;
        let collected = self.snapshot_collected_only(project.as_str()).await?;
        let view = RevisionView::new(self.clone(), collected);
        findings.issues(self, &view, project).await
    }

    async fn derive_all(
        &self,
        attempt: &Attempt,
        sources: &RdfSources,
        revision: &NamedNode,
    ) -> Result<Findings> {
        let resources = self.reasoning.resources();
        let memory = resources.machine.memory();
        let free = FreeAtStart {
            memory: memory.map(|memory| memory.free),
            disk:   resources.machine.temporary_disk(),
        };
        let report = findings::report_graph(revision);
        let iri = |node: &NamedNode| {
            Iri::parse_owned(node.as_str().to_owned())
                .map_err(|_| anyhow::anyhow!("{node} is no IRI"))
        };
        let mut engine = Engine::new()
            .own_scope(iri(revision)?)
            .report_in(TermBridge::model_graph(&report)?)
            .scratch(resources.scratch.clone());
        if let Some(memory) = memory {
            engine = engine.memory(memory.for_engine());
        }
        let graph = GraphName::DefaultGraph;
        let mut results = Results {
            facts:    InferredFacts::new(attempt, &graph, resources)
                .with_report(&report),
            findings: Findings::default(),
        };
        let end = engine.run(StatedRdf::of(self, sources), &mut results).await;
        if let Some(shortage) = Shortage::behind(&end) {
            let found = results.facts.found();
            return Err(OutOfResources { shortage, found, free }.into());
        }
        match end.context("the engine failed")? {
            RunEnd::Complete(counts) => {
                results.facts.finish().await?;
                attempt
                    .push(record(
                        revision,
                        &report,
                        sources.0.len() as u64,
                        &counts,
                    ))
                    .await?;
                Ok(results.findings)
            },
            RunEnd::Limit(limit, _) => bail!("{limit}"),
        }
    }

    /// Whether the project, or a profile of it, turns the full run off.
    async fn is_inference_off(&self, project: &NamedNode) -> Result<bool> {
        let mut rows = self
            .select(format!(
                "SELECT ?owner WHERE {{ GRAPH ?graph {{ ?owner {} false }} \
                 GRAPH <{CONTROL}> {{ ?graph {} ?attempt . ?attempt {} \
                 {project} ; {} \"collect\" . ?version {} ?attempt . \
                 ?contribution {} ?version }} }} LIMIT 1",
                term("inference"),
                term("attempt"),
                term("project"),
                term("stage"),
                term("data"),
                term("head"),
            ))
            .await?;
        Ok(rows.next().await?.is_some())
    }
}

/// What made the facts and the report.
fn record(
    revision: &NamedNode,
    report: &NamedNode,
    sources: u64,
    counts: &RunCounts,
) -> Vec<Quad> {
    let text = |value: &str| Term::from(Literal::new_simple_literal(value));
    let put = |predicate: NamedNode, value: Term| {
        Quad::new(revision.clone(), predicate, value, report.clone())
    };
    let count = |value: u64| Term::from(Literal::from(value));
    // bounded: five statements.
    vec![
        put(term("checkedSources"), count(sources)),
        put(term("statedFacts"), count(counts.statements)),
        put(term("derivedFacts"), count(counts.facts)),
        put(term("reasonEngine"), text(engine_version())),
        put(
            term("reasonProfile"),
            text("OWL 2 RL and the SHACL shapes of the sources"),
        ),
    ]
}

/// Write `quads` in chunks that the dataset accepts.
async fn push(attempt: &Attempt, quads: Vec<Quad>) -> Result<()> {
    let mut chunk = Vec::new(); // bounded: MAX_CHUNK_QUADS, MAX_CHUNK_BYTES.
    let mut bytes = 0;
    for quad in quads {
        let size = Attempt::staged_bytes(&quad);
        if chunk.len() == MAX_CHUNK_QUADS || bytes + size > MAX_CHUNK_BYTES {
            attempt.push(std::mem::take(&mut chunk)).await?;
            bytes = 0;
        }
        bytes += size;
        chunk.push(quad);
    }
    if !chunk.is_empty() {
        attempt.push(chunk).await?;
    }
    Ok(())
}
