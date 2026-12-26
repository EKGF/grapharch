//! What evaluating one query costs, for tests that bound it.
use {
    super::{Dataset, backend::BackendStore},
    oxigraph::sparql::{QueryResults, SparqlEvaluator},
    serde::Deserialize,
};

/// One node of Oxigraph's query explanation with evaluation statistics.
#[derive(Deserialize)]
struct PlanNode {
    #[serde(rename = "number of results", default)]
    results:  u64,
    #[serde(default)]
    children: Vec<PlanNode>,
}

impl PlanNode {
    /// Solutions produced by this node and all of its descendants,
    /// including every evaluation of a nested `EXISTS`.
    fn work(&self) -> u64 {
        self.results + self.children.iter().map(Self::work).sum::<u64>()
    }
}

#[derive(Deserialize)]
struct Explanation {
    plan: PlanNode,
}

impl Dataset {
    /// The rows `query` returns and the solutions its evaluation produces on
    /// the way, on an embedded dataset.
    pub fn rows_and_work(&self, query: &str) -> anyhow::Result<(usize, u64)> {
        let BackendStore::Embedded(store) = self.store.as_ref() else {
            anyhow::bail!("only an embedded dataset explains its queries")
        };
        let (results, explanation) = SparqlEvaluator::new()
            .parse_query(query)?
            .on_store(store)
            .compute_statistics()
            .explain();
        let QueryResults::Solutions(solutions) = results? else {
            anyhow::bail!("expected solutions")
        };
        let mut rows = 0;
        for solution in solutions {
            solution?;
            rows += 1;
        }
        let mut json = Vec::new();
        explanation.write_in_json(&mut json)?;
        let explanation: Explanation = serde_json::from_slice(&json)?;
        Ok((rows, explanation.plan.work()))
    }
}
