//! The mandatory Reason stage: every project snapshot a build pins carries
//! the RDFS subclass closure of its current collected input.
use {
    super::{CONTROL, Dataset, ReasoningBudget, issue, original_graph},
    crate::namespace::term,
    anyhow::{Result, ensure},
    oxigraph::sparql::QueryResults,
    oxrdf::{BlankNode, GraphName, NamedNode, Term},
    std::sync::Arc,
    tokio::sync::Mutex,
    tokio_util::sync::CancellationToken,
};

/// The processor owning each graph's inferred contribution.
pub(super) const PROCESSOR: &str = "urn:grapharch:reason:rdfs-subclass";
/// Most original logical graphs with subclass assertions one project reasons
/// over.
const MAX_GRAPHS: usize = 4096;

/// How one dataset runs the Reason stage: one run at a time, within one
/// budget.
#[derive(Clone)]
pub(crate) struct ReasonStage {
    budget: ReasoningBudget,
    serial: Arc<Mutex<()>>,
}

impl ReasonStage {
    pub(crate) fn new(budget: ReasoningBudget) -> Self {
        Self { budget, serial: Arc::new(Mutex::new(())) }
    }
}

impl Default for ReasonStage {
    fn default() -> Self { Self::new(ReasoningBudget::DEFAULT) }
}

impl Dataset {
    /// Reason within `budget` instead of the default build budget.
    #[cfg(test)]
    pub(crate) fn with_reasoning_budget(
        mut self,
        budget: ReasoningBudget,
    ) -> Self {
        self.reasoning = ReasonStage::new(budget);
        self
    }

    /// Bring `project`'s inference up to date with its collected input.
    ///
    /// Each original logical graph with subclass assertions is reasoned over
    /// separately; a graph without them has no RDFS subclass consequence.
    /// A graph whose inference is current is skipped, and so is one whose
    /// failure on this input is already a quality issue. A failed run
    /// leaves the graph without inference and records the issue; an
    /// outdated contribution is withdrawn, never reused.
    pub(crate) async fn ensure_reasoned(&self, project: &str) -> Result<()> {
        let _serial = self.reasoning.serial.lock().await;
        if self.settled.is_reasoned(project) {
            return Ok(());
        }
        let mut clock = crate::stage_clock::StageClock::start();
        let before = self.settled.writes();
        self.reason(project).await?;
        // A run that wrote inference is confirmed by the next one.
        if self.is_exclusive() && self.settled.writes() == before {
            self.settled.reasoned(project, before);
        }
        clock.lap("reason");
        Ok(())
    }

    async fn reason(&self, project: &str) -> Result<()> {
        let project_id = NamedNode::new(project)?;
        // Without subclass assertions or earlier inference there is nothing
        // to reason over, and the engine definitions are not retained.
        let collected = self.snapshot_collected_only(project).await?;
        if self.subclass_graphs(&collected).await?.is_empty() &&
            !self.has_inference(&project_id).await?
        {
            return Ok(());
        }
        let input = self.snapshot_collected_for(project).await?;
        let graphs = self.subclass_graphs(&input).await?;
        self.withdraw_outdated(&project_id, &input, &graphs).await?;
        for selected in &graphs {
            if self.reasoned_from(&project_id, selected, &input).await? ||
                self.is_current(
                    super::super::Stage::Document,
                    project,
                    issue::PROCESSOR,
                    selected,
                    input.as_str(),
                )
                .await?
            {
                continue;
            }
            let graph = parse_graph(selected)?;
            let run = self
                .reason_subclasses(
                    project,
                    self.reasoning.budget.over(graph.clone()),
                    CancellationToken::new(),
                )
                .await;
            match run {
                Ok(_) => {
                    self.remove(project, issue::PROCESSOR, selected).await?
                },
                Err(failure) => {
                    self.remove(project, PROCESSOR, selected).await?;
                    // Collection completing meanwhile is a race, not a
                    // content problem: the next snapshot reasons again.
                    if self.snapshot_collected_for(project).await? == input {
                        issue::ReasoningIssue::of(&graph, &failure)
                            .record(self, &project_id, selected, &input)
                            .await?;
                    }
                },
            }
        }
        Ok(())
    }

    /// The N-Quads spelling of each original graph in `input` that holds a
    /// subclass assertion.
    async fn subclass_graphs(&self, input: &NamedNode) -> Result<Vec<String>> {
        let pattern = Dataset::logical_pattern(
            input,
            "?s <http://www.w3.org/2000/01/rdf-schema#subClassOf> ?o",
            0,
        );
        let mut rows = self
            .select(format!(
                "SELECT DISTINCT ?graph WHERE {{ {pattern} GRAPH <{CONTROL}> \
                 {{ ?_physical0 {} ?graph }} }} ORDER BY ?graph",
                term("original")
            ))
            .await?;
        // bounded: MAX_GRAPHS distinct graph names.
        let mut graphs = Vec::new();
        while let Some(row) = rows.next().await? {
            let Some(Term::Literal(graph)) = row.get("graph") else {
                anyhow::bail!("original graph must be a literal")
            };
            ensure!(
                graphs.len() < MAX_GRAPHS,
                "more than {MAX_GRAPHS} graphs hold subclass assertions"
            );
            graphs.push(graph.value().to_owned());
        }
        Ok(graphs)
    }

    /// Whether the project has a current inference contribution.
    async fn has_inference(&self, project: &NamedNode) -> Result<bool> {
        let query = format!(
            "ASK {{ GRAPH <{CONTROL}> {{ ?owner {} ?version . ?version {} \
             ?attempt . ?attempt {} {project} ; {} <{PROCESSOR}> }} }}",
            term("head"),
            term("data"),
            term("project"),
            term("collector"),
        );
        self.observe(move |store| {
            match store.query(&query)? {
                QueryResults::Boolean(found) => Ok(found),
                _ => anyhow::bail!("expected inference presence result"),
            }
        })
        .await
    }

    /// Whether the graph's current inference was computed from `input`.
    async fn reasoned_from(
        &self,
        project: &NamedNode,
        selected: &str,
        input: &NamedNode,
    ) -> Result<bool> {
        let query = format!(
            "ASK {{ GRAPH <{CONTROL}> {{ ?owner {} ?version . ?version {} \
             ?attempt . ?attempt {} \"reason\" ; {} {project} ; {} \
             <{PROCESSOR}> ; {} {} ; {} {input} }} }}",
            term("head"),
            term("data"),
            term("stage"),
            term("project"),
            term("collector"),
            term("source"),
            oxrdf::Literal::new_simple_literal(selected),
            term("reasonInput"),
        );
        self.observe(move |store| {
            match store.query(&query)? {
                QueryResults::Boolean(found) => Ok(found),
                _ => anyhow::bail!("expected reasoning currency result"),
            }
        })
        .await
    }

    /// Withdraw inference computed from another input for a graph that no
    /// longer holds subclass assertions; it would make every snapshot stale.
    async fn withdraw_outdated(
        &self,
        project: &NamedNode,
        input: &NamedNode,
        graphs: &[String],
    ) -> Result<()> {
        let mut rows = self
            .select(format!(
                "SELECT DISTINCT ?selected WHERE {{ GRAPH <{CONTROL}> {{ \
                 ?owner {} ?version . ?version {} ?attempt . ?attempt {} \
                 \"reason\" ; {} {project} ; {} <{PROCESSOR}> ; {} ?selected \
                 ; {} ?input FILTER(?input != {input}) }} }}",
                term("head"),
                term("data"),
                term("stage"),
                term("project"),
                term("collector"),
                term("source"),
                term("reasonInput"),
            ))
            .await?;
        // bounded: one entry per reasoned graph, at most MAX_GRAPHS more
        // than the current ones.
        let mut outdated = Vec::new();
        while let Some(row) = rows.next().await? {
            let Some(Term::Literal(selected)) = row.get("selected") else {
                anyhow::bail!("reasoned graph must be a literal")
            };
            if !graphs.iter().any(|graph| graph == selected.value()) {
                ensure!(
                    outdated.len() < MAX_GRAPHS,
                    "more than {MAX_GRAPHS} outdated reasoned graphs"
                );
                outdated.push(selected.value().to_owned());
            }
        }
        for selected in outdated {
            self.remove(project.as_str(), PROCESSOR, &selected).await?;
        }
        Ok(())
    }
}

/// Read back an original graph's N-Quads spelling.
fn parse_graph(spelling: &str) -> Result<GraphName> {
    let graph = if spelling == GraphName::DefaultGraph.to_string() {
        GraphName::DefaultGraph
    } else if let Some(iri) = spelling
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
    {
        NamedNode::new(iri)?.into()
    } else if let Some(id) = spelling.strip_prefix("_:") {
        BlankNode::new(id)?.into()
    } else {
        anyhow::bail!("invalid original graph spelling: {spelling}")
    };
    debug_assert_eq!(original_graph(&graph).value(), spelling);
    Ok(graph)
}
