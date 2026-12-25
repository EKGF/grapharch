//! Store adapter for the exact two-rule RDFS executor.
use {
    super::{CONTROL, Dataset, identity, original_graph},
    crate::namespace::term,
    inference_engine::reasoning::{Evidence, Inference, ReasoningStore},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::io,
    tokio_util::sync::CancellationToken,
    uuid::Uuid,
};

const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

mod budget;
mod evidence;
mod issue;
mod round;
mod run;
mod stage;
#[cfg(test)]
use issue::ReasoningIssue;
use round::Round;
pub(crate) use stage::ReasonStage;
pub use {budget::ReasoningBudget, run::ReasoningConfig};
#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod tests;

fn error(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

/// Exact term spellings are indexed as literals, including blank identifiers.
/// This also permits generalized triples without invalid RDF subjects.
fn encoded(value: &Term) -> Literal {
    Literal::new_simple_literal(value.to_string())
}

/// The identity of a tuple in the scratch graph, from its exact spelling.
fn tuple_id(triple: &[Term; 3]) -> NamedNode {
    let spelling = triple.each_ref().map(ToString::to_string);
    identity("reason-tuple", &[
        &spelling[0],
        &spelling[1],
        &spelling[2],
    ])
}

pub(super) struct Adapter {
    dataset:      Dataset,
    graph:        NamedNode,
    ordinal:      u64,
    bytes:        u64,
    byte_limit:   u64,
    cancellation: CancellationToken,
}

impl Adapter {
    #[cfg(test)]
    pub(super) async fn new(
        dataset: Dataset,
        snapshot: NamedNode,
        selected: GraphName,
    ) -> io::Result<Self> {
        Self::configured(
            dataset,
            snapshot,
            selected,
            1024 * 1024 * 1024,
            CancellationToken::new(),
        )
        .await
    }

    async fn configured(
        dataset: Dataset,
        snapshot: NamedNode,
        selected: GraphName,
        byte_limit: u64,
        cancellation: CancellationToken,
    ) -> io::Result<Self> {
        let mut adapter = Self {
            dataset,
            graph: NamedNode::new_unchecked(format!(
                "urn:grapharch:reason-scratch:{}",
                Uuid::new_v4()
            )),
            ordinal: 0,
            bytes: 0,
            byte_limit,
            cancellation,
        };
        let result: io::Result<()> = async {
            // Only the premises the subclass profile can use: every
            // subclass assertion, and each type assertion of a class that
            // has a superclass in the selected graph.
            let original = original_graph(&selected);
            let in_selected = |index: u16| {
                format!(
                    "GRAPH <{CONTROL}> {{ ?_physical{index} {} {original} }}",
                    term("original")
                )
            };
            let subclass = Dataset::logical_pattern(
                &snapshot,
                &format!("?s <{SUBCLASS}> ?o"),
                0,
            );
            let typed = Dataset::logical_pattern(
                &snapshot,
                &format!("?s <{TYPE}> ?o"),
                1,
            );
            let superclass = Dataset::logical_pattern(
                &snapshot,
                &format!("?o <{SUBCLASS}> ?_super"),
                2,
            );
            let query = format!(
                "SELECT DISTINCT ?s ?p ?o WHERE {{ {{ {subclass} {} \
                 BIND(<{SUBCLASS}> AS ?p) }} UNION {{ {typed} {} FILTER \
                 EXISTS {{ {superclass} FILTER EXISTS {{ {} }} }} \
                 BIND(<{TYPE}> AS ?p) }} }}",
                in_selected(0),
                in_selected(1),
                in_selected(2),
            );
            let mut rows =
                adapter.dataset.select(query).await.map_err(error)?;
            while let Some(row) = rows.next().await.map_err(error)? {
                let triple =
                    [row["s"].clone(), row["p"].clone(), row["o"].clone()];
                adapter.stage(triple, None).await?;
            }
            Ok(())
        }
        .await;
        if let Err(failure) = result {
            adapter.discard().await?;
            return Err(failure);
        }
        Ok(adapter)
    }

    async fn stage(
        &mut self,
        triple: [Term; 3],
        inference: Option<Inference<Term>>,
    ) -> io::Result<bool> {
        if self.is_cancelled() {
            return Err(error("reasoning cancelled"));
        }
        if self.contains(&triple).await? {
            return Ok(false);
        }
        let id = tuple_id(&triple);
        // bounded: four tuple fields and one fixed two-premise proof.
        let mut quads = Vec::with_capacity(11);
        for (name, value) in
            ["reasonSubject", "reasonPredicate", "reasonObject"]
                .into_iter()
                .zip(&triple)
        {
            quads.push(Quad::new(
                id.clone(),
                term(name),
                encoded(value),
                self.graph.clone(),
            ));
        }
        let next = if inference.is_some() {
            self.ordinal
                .checked_add(1)
                .ok_or_else(|| error("inference ordinal overflow"))?
        } else {
            0
        };
        quads.push(Quad::new(
            id.clone(),
            term("reasonOrdinal"),
            Literal::from(next),
            self.graph.clone(),
        ));
        if let Some(inference) = inference {
            let Evidence::Rule { rule, premises } = inference.evidence else {
                return Err(error(
                    "subclass executor supplied unsupported non-rule evidence",
                ));
            };
            quads.push(Quad::new(
                id.clone(),
                term("reasonRule"),
                Literal::new_simple_literal(format!("{rule:?}")),
                self.graph.clone(),
            ));
            for (index, premise) in premises.iter().enumerate() {
                quads.push(Quad::new(
                    id.clone(),
                    term(
                        if index == 0 {
                            "reasonPremiseOne"
                        } else {
                            "reasonPremiseTwo"
                        },
                    ),
                    tuple_id(premise),
                    self.graph.clone(),
                ));
            }
        }
        let bytes = quads.iter().try_fold(0u64, |n, q| {
            n.checked_add(q.to_string().len() as u64)
                .ok_or_else(|| error("scratch byte overflow"))
        })?;
        let total = self
            .bytes
            .checked_add(bytes)
            .ok_or_else(|| error("scratch byte overflow"))?;
        if total > self.byte_limit {
            return Err(io::Error::other(budget::ScratchExhausted));
        }
        self.dataset
            .run(move |store| {
                store.transaction::<_, io::Error>(|mut tx| {
                    for quad in &quads {
                        tx.insert(quad.as_ref())?;
                    }
                    Ok(())
                })?;
                Ok(())
            })
            .await
            .map_err(error)?;
        self.bytes = total;
        self.ordinal = self.ordinal.max(next);
        Ok(true)
    }

    pub(super) async fn discard(self) -> io::Result<()> {
        self.dataset
            .run(move |store| {
                store.update(&format!("DROP SILENT GRAPH {}", self.graph))?;
                Ok(())
            })
            .await
            .map_err(error)
    }
}

impl ReasoningStore for Adapter {
    type Error = io::Error;
    type Snapshot = Round;
    type Term = Term;

    async fn resolve_iri(&mut self, iri: &str) -> io::Result<Term> {
        Ok(NamedNode::new(iri).map_err(error)?.into())
    }

    async fn snapshot(&mut self) -> io::Result<Round> {
        Ok(Round {
            dataset:       self.dataset.clone(),
            graph:         self.graph.clone(),
            watermark:     self.ordinal,
            inferred_only: false,
            cancellation:  self.cancellation.clone(),
        })
    }

    async fn contains(&mut self, triple: &[Term; 3]) -> io::Result<bool> {
        self.dataset
            .states_any(
                &self.graph,
                &tuple_id(triple),
                &term("reasonOrdinal"),
            )
            .await
            .map_err(error)
    }

    async fn insert_inferred(
        &mut self,
        inference: Inference<Term>,
    ) -> io::Result<bool> {
        self.stage(inference.triple.clone(), Some(inference)).await
    }

    fn is_cancelled(&self) -> bool { self.cancellation.is_cancelled() }
}
