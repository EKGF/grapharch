//! Store adapter for the exact two-rule RDFS executor.
use {
    super::{CONTROL, Dataset, Rows, identity, original_graph},
    crate::namespace::term,
    inference_engine::reasoning::{
        Evidence,
        Inference,
        ReasoningStore,
        TripleCursor,
        TripleSource,
    },
    oxigraph::sparql::QueryResults,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{collections::HashSet, io},
    tokio_util::sync::CancellationToken,
    uuid::Uuid,
};

const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

mod budget;
mod evidence;
mod issue;
mod run;
mod stage;
#[cfg(test)]
use issue::ReasoningIssue;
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

/// The assertions of one original graph in one snapshot.
pub(super) struct Premises {
    pub(super) snapshot: NamedNode,
    pub(super) selected: GraphName,
}

impl Premises {
    fn asserted(&self, pattern: &str) -> String {
        format!(
            "{} GRAPH <{CONTROL}> {{ ?_physical0 {} {} }}",
            Dataset::logical_pattern(&self.snapshot, pattern, 0),
            term("original"),
            original_graph(&self.selected)
        )
    }

    /// Every class with a superclass, and that superclass.
    fn subclasses(&self) -> String {
        format!(
            "SELECT DISTINCT ?s ?o WHERE {{ {} }}",
            self.asserted(&format!("?s <{SUBCLASS}> ?o"))
        )
    }

    /// The instances of one class. One query for all classes read the type
    /// of every resource in the dataset, also those of other projects.
    pub(super) fn instances(&self, class: &Term) -> String {
        if class.is_named_node() {
            format!(
                "SELECT DISTINCT ?s WHERE {{ {} }}",
                self.asserted(&format!("?s <{TYPE}> {class}"))
            )
        } else {
            format!(
                "SELECT DISTINCT ?s ?o WHERE {{ {} FILTER(isBlank(?o)) }}",
                self.asserted(&format!("?s <{TYPE}> ?o"))
            )
        }
    }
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
        if let Err(failure) = adapter
            .stage_premises(&Premises { snapshot, selected })
            .await
        {
            adapter.discard().await?;
            return Err(failure);
        }
        Ok(adapter)
    }

    /// Stage only the premises the subclass profile can use: every subclass
    /// assertion, and each type assertion of a class that has a superclass
    /// in the selected graph.
    async fn stage_premises(&mut self, premises: &Premises) -> io::Result<()> {
        let mut classes = HashSet::new(); // bounded: the staged assertions.
        let mut rows = self
            .dataset
            .select(premises.subclasses())
            .await
            .map_err(error)?;
        while let Some(row) = rows.next().await.map_err(error)? {
            let class = row["s"].clone();
            let triple = [
                class.clone(),
                NamedNode::new_unchecked(SUBCLASS).into(),
                row["o"].clone(),
            ];
            self.stage(triple, None).await?;
            classes.insert(class);
        }
        for class in &classes {
            let mut rows = self
                .dataset
                .select(premises.instances(class))
                .await
                .map_err(error)?;
            while let Some(row) = rows.next().await.map_err(error)? {
                let triple = [
                    row["s"].clone(),
                    NamedNode::new_unchecked(TYPE).into(),
                    class.clone(),
                ];
                // A blank class cannot be named in a query.
                if row.get("o").is_none_or(|found| found == class) {
                    self.stage(triple, None).await?;
                }
            }
        }
        Ok(())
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

pub(super) struct Round {
    dataset:       Dataset,
    graph:         NamedNode,
    watermark:     u64,
    inferred_only: bool,
    cancellation:  CancellationToken,
}

pub(super) struct Cursor(Rows, CancellationToken);

impl TripleCursor for Cursor {
    type Error = io::Error;
    type Term = Term;

    async fn next(&mut self) -> io::Result<Option<[Term; 3]>> {
        let row = tokio::select! {
            biased;
            _ = self.1.cancelled() => return Err(error("reasoning cancelled")),
            row = self.0.next() => row.map_err(error)?,
        };
        let Some(row) = row else {
            return Ok(None);
        };
        let parse = |name: &str| -> io::Result<Term> {
            let Some(Term::Literal(value)) = row.get(name) else {
                return Err(error("invalid reasoning scratch term"));
            };
            value.value().parse().map_err(error)
        };
        Ok(Some([parse("s")?, parse("p")?, parse("o")?]))
    }
}

impl TripleSource for Round {
    type Cursor = Cursor;
    type Error = io::Error;
    type Term = Term;

    async fn scan(&self, pattern: [Option<Term>; 3]) -> io::Result<Cursor> {
        let mut filters = if self.inferred_only {
            " FILTER(?ordinal > 0)".to_owned()
        } else {
            String::new()
        };
        // Filters alone read every tuple. A bound subject or object, given as
        // a pattern of its own, selects its few tuples from the index first;
        // most tuples share a predicate, so that one only filters.
        let anchor = match &pattern {
            [Some(subject), ..] => {
                format!(
                    "?tuple {} {} . ",
                    term("reasonSubject"),
                    encoded(subject)
                )
            },
            [None, _, Some(object)] => {
                format!(
                    "?tuple {} {} . ",
                    term("reasonObject"),
                    encoded(object)
                )
            },
            _ => String::new(),
        };
        for (name, value) in ["s", "p", "o"].into_iter().zip(pattern) {
            if let Some(value) = value {
                filters.push_str(&format!(
                    " FILTER(sameTerm(?{name}, {}))",
                    encoded(&value)
                ));
            }
        }
        let query = format!(
            "SELECT ?s ?p ?o WHERE {{ GRAPH {} {{ {anchor}?tuple {} ?s ; {} \
             ?p ; {} ?o ; {} ?ordinal . FILTER(?ordinal <= {}) {filters} }} \
             }} ORDER BY ?s ?p ?o",
            self.graph,
            term("reasonSubject"),
            term("reasonPredicate"),
            term("reasonObject"),
            term("reasonOrdinal"),
            self.watermark
        );
        Ok(Cursor(
            self.dataset.select(query).await.map_err(error)?,
            self.cancellation.clone(),
        ))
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
        let query = format!(
            "ASK {{ GRAPH {} {{ {} {} ?ordinal }} }}",
            self.graph,
            tuple_id(triple),
            term("reasonOrdinal")
        );
        self.dataset
            .run(move |store| {
                match store.query(&query)? {
                    QueryResults::Boolean(found) => Ok(found),
                    _ => anyhow::bail!("expected inference membership result"),
                }
            })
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
