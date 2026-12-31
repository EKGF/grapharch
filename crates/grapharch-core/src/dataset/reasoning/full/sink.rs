//! Takes what the engine derives and finds.
use {
    super::{
        super::facts::{InferredFacts, Refusal},
        findings::Findings,
    },
    inference_engine::engine::{Finding, ResultSink},
    rdf_structural_model as model,
    std::io,
};

/// Stores the facts and the engine's report, and keeps the findings.
pub(super) struct Results<'a> {
    pub(super) facts:    InferredFacts<'a>,
    pub(super) findings: Findings,
}

impl ResultSink for Results<'_> {
    type Error = Refusal;

    async fn facts(&mut self, facts: Vec<model::Quad>) -> Result<(), Refusal> {
        self.facts.facts(facts).await
    }

    async fn finding(&mut self, finding: Finding) -> Result<(), Refusal> {
        self.findings
            .keep(&finding)
            .map_err(|error| Refusal::Dataset(io::Error::other(error)))
    }
}
