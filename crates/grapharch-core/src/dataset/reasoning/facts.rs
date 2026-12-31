//! Stores the facts that the engine infers.
use {
    super::{nodes, resources::Resources},
    crate::dataset::{Attempt, MAX_CHUNK_BYTES, MAX_CHUNK_QUADS},
    anyhow::Result,
    grapharch_rdf_io::rdf::TermBridge,
    inference_engine::engine::{Finding, ResultSink},
    oxrdf::{GraphName, NamedNode, Quad},
    rdf_structural_model as model,
    std::{fmt, io},
};

/// Why no more facts are stored.
#[derive(Debug)]
pub(super) enum Refusal {
    /// The memory is needed for everything else that runs.
    OutOfMemory,
    /// The dataset did not take a fact.
    Dataset(io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfMemory => formatter.write_str("memory ran out"),
            Self::Dataset(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Refusal {}

/// Writes facts into the graph they were inferred from, as part of one
/// attempt that is published as a whole or not at all.
pub(super) struct InferredFacts<'a> {
    attempt:   &'a Attempt,
    graph:     &'a GraphName,
    /// The graph of the engine's report, which keeps its name.
    report:    Option<GraphName>,
    resources: &'a Resources,
    // bounded: MAX_CHUNK_QUADS statements of MAX_CHUNK_BYTES together.
    pending:   Vec<Quad>,
    bytes:     usize,
    found:     u64,
}

impl<'a> InferredFacts<'a> {
    pub(super) fn new(
        attempt: &'a Attempt,
        graph: &'a GraphName,
        resources: &'a Resources,
    ) -> Self {
        Self {
            attempt,
            graph,
            report: None,
            resources,
            pending: Vec::new(),
            bytes: 0,
            found: 0,
        }
    }

    /// Also store the report that the engine writes in `graph`.
    pub(super) fn with_report(mut self, graph: &NamedNode) -> Self {
        self.report = Some(graph.clone().into());
        self
    }

    /// The facts so far.
    pub(super) fn found(&self) -> u64 { self.found }

    async fn flush(&mut self) -> Result<()> {
        self.bytes = 0;
        if self.pending.is_empty() {
            return Ok(());
        }
        self.attempt.push(std::mem::take(&mut self.pending)).await
    }

    async fn take(&mut self, fact: &model::Quad) -> Result<()> {
        let mut quad = nodes::as_stored(TermBridge::labelled_quad(fact)?);
        if self.report.as_ref() != Some(&quad.graph_name) {
            quad.graph_name = self.graph.clone();
        }
        let bytes = Attempt::staged_bytes(&quad);
        if self.pending.len() == MAX_CHUNK_QUADS ||
            self.bytes + bytes > MAX_CHUNK_BYTES
        {
            self.flush().await?;
        }
        self.bytes += bytes;
        self.pending.push(quad);
        self.found += 1;
        Ok(())
    }

    /// Whether it is time to look, and too little memory is free.
    fn is_out_of_memory(&self) -> bool {
        self.found.is_multiple_of(self.resources.check_every.get()) &&
            self.resources
                .machine
                .memory()
                .is_some_and(super::machine::Memory::is_short)
    }

    /// Store what is left, and tell how many facts there are.
    pub(super) async fn finish(mut self) -> Result<u64> {
        self.flush().await?;
        Ok(self.found)
    }
}

impl ResultSink for InferredFacts<'_> {
    type Error = Refusal;

    async fn facts(&mut self, facts: Vec<model::Quad>) -> Result<(), Refusal> {
        for fact in &facts {
            self.take(fact)
                .await
                .map_err(|error| Refusal::Dataset(io::Error::other(error)))?;
            if self.is_out_of_memory() {
                return Err(Refusal::OutOfMemory);
            }
        }
        Ok(())
    }

    /// The subclass rules check nothing.
    async fn finding(&mut self, _: Finding) -> Result<(), Refusal> { Ok(()) }
}
