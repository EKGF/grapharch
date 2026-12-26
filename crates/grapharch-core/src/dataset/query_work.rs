//! What evaluating one query costs, for tests that bound it.
use {
    super::{Dataset, backend::BackendStore},
    oxigraph::sparql::{QueryResults, SparqlEvaluator},
    serde::Deserialize,
    std::sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// The SELECTs a dataset and its clones ran since a test began to record
/// them.
#[derive(Clone, Default)]
pub(super) struct QueryLog(
    // bounded: the queries of one recorded stage of a test.
    Arc<Mutex<Option<Vec<String>>>>,
);

impl QueryLog {
    fn queries(&self) -> MutexGuard<'_, Option<Vec<String>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn note(&self, query: &str) {
        if let Some(queries) = self.queries().as_mut() {
            queries.push(query.to_owned());
        }
    }
}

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
    /// Record the SELECTs that follow, for [`Self::recorded_work`].
    pub fn record_queries(&self) {
        *self.query_log.queries() = Some(Vec::new());
    }

    /// The solutions that evaluating the recorded SELECTs again produces, and
    /// the end of the recording. Point reads are no SELECTs and cost one
    /// index lookup each.
    pub fn recorded_work(&self) -> anyhow::Result<u64> {
        let queries = self
            .query_log
            .queries()
            .take()
            .ok_or_else(|| anyhow::anyhow!("no query was recorded"))?;
        queries.iter().try_fold(0, |work, query| {
            Ok(work + self.rows_and_work(query)?.1)
        })
    }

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
