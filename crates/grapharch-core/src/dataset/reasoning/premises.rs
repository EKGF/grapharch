//! The statements that the engine reasons over.
use {
    crate::{
        dataset::{CONTROL, Dataset, Rows, original_graph},
        namespace::term,
    },
    anyhow::{Context, Result, bail},
    grapharch_rdf_io::rdf::TermBridge,
    inference_engine::engine::StatementSource,
    oxigraph::sparql::QuerySolution,
    oxrdf::{GraphName, NamedNode, NamedOrBlankNode, Quad, Term},
    rdf_structural_model as model,
    std::io,
};

const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
/// Statements that are given to the engine together.
const TOGETHER: usize = 1024;

/// Every subclass and type assertion of one original graph, read while the
/// engine takes them. The engine keeps each once.
///
/// A type whose class has no superclass is no premise, but the engine must
/// know it: what is stated is not inferred again.
pub(super) struct Premises {
    rows:   Rows,
    bridge: TermBridge,
}

impl Premises {
    pub(super) async fn of(
        dataset: &Dataset,
        snapshot: &NamedNode,
        selected: &GraphName,
    ) -> Result<Self> {
        let original = original_graph(selected);
        let stated = |predicate: &str, index: u16| {
            format!(
                "{{ {} GRAPH <{CONTROL}> {{ ?_physical{index} {} {original} \
                 }} BIND(<{predicate}> AS ?p) }}",
                Dataset::logical_pattern(
                    snapshot,
                    &format!("?s <{predicate}> ?o"),
                    index
                ),
                term("original")
            )
        };
        let rows = dataset
            .select(format!(
                "SELECT ?s ?p ?o WHERE {{ {} UNION {} }}",
                stated(SUBCLASS, 0),
                stated(TYPE, 1)
            ))
            .await?;
        Ok(Self { rows, bridge: TermBridge::of_dataset() })
    }

    fn statement(&self, row: &QuerySolution) -> Result<model::Quad> {
        let subject: NamedOrBlankNode = match &row["s"] {
            Term::NamedNode(node) => node.clone().into(),
            Term::BlankNode(node) => node.clone().into(),
            Term::Literal(_) => bail!("a literal cannot be a subject"),
        };
        let Term::NamedNode(predicate) = &row["p"] else {
            bail!("a predicate must be an IRI")
        };
        let quad = Quad::new(
            subject,
            predicate.clone(),
            row["o"].clone(),
            GraphName::DefaultGraph,
        );
        self.bridge
            .model_quad(&quad)
            .with_context(|| format!("cannot reason over {quad}"))
    }

    async fn read(&mut self) -> Result<Option<Vec<model::Quad>>> {
        // bounded: TOGETHER statements.
        let mut statements = Vec::new();
        while statements.len() < TOGETHER {
            let Some(row) = self.rows.next().await? else {
                break
            };
            statements.push(self.statement(&row)?);
        }
        Ok((!statements.is_empty()).then_some(statements))
    }
}

impl StatementSource for Premises {
    type Error = io::Error;

    async fn next(&mut self) -> io::Result<Option<Vec<model::Quad>>> {
        self.read().await.map_err(io::Error::other)
    }
}
