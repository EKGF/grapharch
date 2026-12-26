use {
    super::{CONTROL, Dataset, Stage, original_graph},
    crate::namespace::term,
    anyhow::{Result, ensure},
    oxigraph::sparql::{QueryResults, QuerySolution},
    oxrdf::{NamedNode, Quad, Term},
    tokio::{sync::mpsc, task::JoinHandle},
};

/// Bounded streaming query results. Dropping the receiver releases a blocked
/// producer.
pub struct Rows(Source);

enum Source {
    /// A query that runs while its rows are read.
    Query {
        receiver: mpsc::Receiver<QuerySolution>,
        task:     Option<JoinHandle<Result<()>>>,
    },
    /// The few rows of a point read.
    Ready(std::vec::IntoIter<QuerySolution>),
}

impl Rows {
    /// Read the next row, propagating parser, evaluator, and producer errors at
    /// EOF.
    pub async fn next(&mut self) -> Result<Option<QuerySolution>> {
        match &mut self.0 {
            Source::Ready(rows) => Ok(rows.next()),
            Source::Query { receiver, task } => {
                if let Some(row) = receiver.recv().await {
                    return Ok(Some(row));
                }
                if let Some(task) = task.take() {
                    task.await??;
                }
                Ok(None)
            },
        }
    }

    /// Rows that are already read.
    pub(super) fn ready(rows: Vec<QuerySolution>) -> Self {
        Self(Source::Ready(rows.into_iter()))
    }
}

impl Dataset {
    /// A logical triple pattern scoped to a pinned snapshot, across
    /// contributions. Use distinct discriminators for joins. Pattern text
    /// is SPARQL authored by the caller; source-native text must be
    /// represented as escaped RDF terms.
    ///
    /// The pattern binds `?_physical{discriminator}`, the physical graph that
    /// holds the matched assertion. Snapshot membership is a `FILTER EXISTS`
    /// on that graph, so the evaluator matches the caller's selective
    /// pattern first and then checks each candidate graph with point
    /// lookups: each nested `EXISTS` holds one quad pattern whose subject or
    /// object the enclosing level has bound, so no level is evaluated as an
    /// unbound scan or hash join over all contributions. A physical graph
    /// belongs to exactly one attempt, one version
    /// and, within a snapshot, at most one owner, so the filter keeps the
    /// solution multiplicity of the equivalent join. Joining the membership
    /// chain instead let the planner enumerate every visible contribution
    /// for each outer solution, which made optional and negated logical
    /// patterns quadratic in the number of contributions. Reach the
    /// contribution's attempt through [`Self::logical_attempt`].
    pub fn logical_pattern(
        snapshot: &NamedNode,
        pattern: &str,
        discriminator: u16,
    ) -> String {
        format!(
            "GRAPH ?_physical{discriminator} {{ {pattern} }} FILTER EXISTS {{ \
             GRAPH <{CONTROL}> {{ ?_physical{discriminator} {} \
             ?_attempt{discriminator} }} FILTER EXISTS {{ GRAPH <{CONTROL}> \
             {{ ?_version{discriminator} {} ?_attempt{discriminator} }} \
             FILTER EXISTS {{ GRAPH {snapshot} {{ ?_owner{discriminator} {} \
             ?_version{discriminator} }} }} }} }}",
            term("attempt"),
            term("data"),
            term("head"),
        )
    }

    /// Match one graph pattern like [`Self::logical_pattern`], in a snapshot
    /// of only a few contributions, such as that of one source file.
    ///
    /// The contributions are enumerated first, so the work depends on them
    /// and not on what the rest of the dataset asserts. In a snapshot of a
    /// whole project that order costs every contribution for each match.
    pub fn contribution_pattern(
        snapshot: &NamedNode,
        pattern: &str,
        discriminator: u16,
    ) -> String {
        format!(
            "GRAPH {snapshot} {{ ?_owner{discriminator} {} \
             ?_version{discriminator} }} GRAPH <{CONTROL}> {{ \
             ?_version{discriminator} {} ?_attempt{discriminator} . \
             ?_physical{discriminator} {} ?_attempt{discriminator} }} GRAPH \
             ?_physical{discriminator} {{ {pattern} }}",
            term("head"),
            term("data"),
            term("attempt"),
        )
    }

    /// Keep a match of the [`Self::logical_pattern`] with the same
    /// discriminator only when a contribution of `stage` asserts it.
    ///
    /// Like the membership of the pattern this is a nested filter, looked up
    /// for each match. As a join, the planner enumerated every contribution
    /// of the stage first.
    pub fn logical_stage(stage: Stage, discriminator: u16) -> String {
        format!(
            "FILTER EXISTS {{ GRAPH <{CONTROL}> {{ ?_physical{discriminator} \
             {} ?_staged{discriminator} }} FILTER EXISTS {{ GRAPH <{CONTROL}> \
             {{ ?_staged{discriminator} {} \"{}\" }} }} }}",
            term("attempt"),
            term("stage"),
            stage.name(),
        )
    }

    /// Further optional statements of the contribution that a
    /// [`Self::logical_pattern`] with the same discriminator matched.
    ///
    /// Place these after every required pattern. The store orders the joins
    /// of one flat group, of each side of an OPTIONAL and of each branch of
    /// a UNION, but takes a nested group that is joined with something else,
    /// or a join inside FILTER EXISTS, as written: a Cartesian product. An
    /// OPTIONAL inside a joined GRAPH block is such a nested group. Nest one
    /// FILTER EXISTS in another instead of joining inside it.
    pub fn logical_optional(pattern: &str, discriminator: u16) -> String {
        format!(
            "OPTIONAL {{ GRAPH ?_physical{discriminator} {{ {pattern} }} }}"
        )
    }

    /// Control-graph triples binding `?_attempt{discriminator}` to the
    /// attempt that wrote the physical graph matched by the
    /// [`Self::logical_pattern`] with the same discriminator. Place them
    /// inside a `GRAPH <urn:grapharch:control>` block.
    pub fn logical_attempt(discriminator: u16) -> String {
        format!(
            "?_physical{discriminator} {} ?_attempt{discriminator} .",
            term("attempt")
        )
    }

    /// Execute an explicit SPARQL SELECT through a bounded result channel.
    /// Control graphs are visible to inspection queries; use logical_pattern
    /// for publication data so staging and superseded contributions cannot
    /// leak in.
    pub async fn select(&self, query: String) -> Result<Rows> {
        #[cfg(any(test, feature = "select-counter"))]
        self.select_calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ensure!(
            query.len() <= 64 * 1024,
            "query exceeds byte limit"
        );
        #[cfg(any(test, feature = "query-work"))]
        self.query_log.note(&query);
        tracing::trace!(%query, "executing SPARQL SELECT");
        let store = self.store.clone();
        let (sender, receiver) = mpsc::channel(2);
        let task = tokio::task::spawn_blocking(move || {
            let started = std::time::Instant::now();
            let QueryResults::Solutions(rows) = store.query(query.as_str())?
            else {
                anyhow::bail!("expected SELECT query")
            };
            let mut count = 0_usize;
            // How long the reader of the rows kept this query waiting.
            let mut waited = std::time::Duration::ZERO;
            for row in rows {
                count += 1;
                let row = row?;
                ensure!(
                    row.len() <= 32,
                    "query exceeds projected-column limit"
                );
                let sending = std::time::Instant::now();
                if sender.blocking_send(row).is_err() {
                    break;
                }
                waited += sending.elapsed();
            }
            tracing::debug!(
                target: "grapharch::sparql",
                elapsed_us = (started.elapsed() - waited).as_micros(),
                waited_us = waited.as_micros(),
                rows = count,
                %query,
                "SPARQL SELECT finished"
            );
            Ok(())
        });
        Ok(Rows(Source::Query { receiver, task: Some(task) }))
    }
}

impl Dataset {
    /// Query a pinned snapshot for a logical quad, preserving source graph
    /// identity.
    pub async fn contains(
        &self,
        snapshot: &NamedNode,
        quad: Quad,
    ) -> Result<bool> {
        let snapshot = snapshot.clone();
        self.observe(move |store| {
            let original = original_graph(&quad.graph_name);
            let query = format!(
                "ASK {{ GRAPH {snapshot} {{ ?owner {} ?version }} GRAPH \
                 <{CONTROL}> {{ ?version {} ?attempt . ?physical {} ?attempt \
                 ; {} {original} }} GRAPH ?physical {{ {} {} {} }} }}",
                term("head"),
                term("data"),
                term("attempt"),
                term("original"),
                quad.subject,
                quad.predicate,
                quad.object
            );
            match store.query(query.as_str())? {
                QueryResults::Boolean(value) => Ok(value),
                _ => anyhow::bail!("expected ASK result"),
            }
        })
        .await
    }

    /// Number of distinct active assertions, counting independent
    /// contributions.
    pub async fn active_count(&self) -> Result<u64> {
        self.observe(|store| {
            let query = format!(
                "SELECT (COUNT(*) AS ?count) WHERE {{ GRAPH <{CONTROL}> {{ \
                 ?owner {} ?version . ?version {} ?attempt . ?physical {} \
                 ?attempt }} GRAPH ?physical {{ ?s ?p ?o }} }}",
                term("head"),
                term("data"),
                term("attempt")
            );
            let QueryResults::Solutions(mut rows) =
                store.query(query.as_str())?
            else {
                anyhow::bail!("expected count")
            };
            let row = rows
                .next()
                .transpose()?
                .ok_or_else(|| anyhow::anyhow!("missing count"))?;
            let Some(Term::Literal(count)) = row.get("count") else {
                anyhow::bail!("invalid count")
            };
            Ok(count.value().parse()?)
        })
        .await
    }
}
