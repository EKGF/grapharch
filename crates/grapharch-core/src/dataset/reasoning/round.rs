//! One round of the executor: the tuples staged before it, matched by their
//! exact terms.
use {
    super::{encoded, error},
    crate::{
        dataset::{Dataset, Rows},
        namespace::term,
    },
    inference_engine::reasoning::{TripleCursor, TripleSource},
    oxigraph::sparql::{QuerySolution, Variable},
    oxrdf::{NamedNode, NamedOrBlankNode, Term},
    std::{io, sync::Arc},
    tokio_util::sync::CancellationToken,
};

/// Most tuples that share a subject or object a lookup reads; more are
/// streamed by a query.
const MAX_TUPLES: usize = 4096;

pub(in crate::dataset) struct Round {
    pub dataset:       Dataset,
    pub graph:         NamedNode,
    pub watermark:     u64,
    pub inferred_only: bool,
    pub cancellation:  CancellationToken,
}

pub(in crate::dataset) struct Cursor(Rows, CancellationToken);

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
        if let Some(rows) = self.lookup(&pattern).await? {
            return Ok(Cursor(rows, self.cancellation.clone()));
        }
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

impl Round {
    /// The tuples matching a `pattern` with a bound subject or object, read
    /// from the indexes of an embedded store in the order of the query.
    /// `None` leaves the scan to the query.
    async fn lookup(
        &self,
        pattern: &[Option<Term>; 3],
    ) -> io::Result<Option<Rows>> {
        let (property, anchor) = match pattern {
            [Some(subject), ..] => ("reasonSubject", encoded(subject)),
            [None, _, Some(object)] => ("reasonObject", encoded(object)),
            _ => return Ok(None),
        };
        let wanted = pattern
            .each_ref()
            .map(|term| term.as_ref().map(|term| Term::from(encoded(term))));
        let (graph, watermark, inferred_only) = (
            self.graph.clone(),
            self.watermark,
            self.inferred_only,
        );
        let fields = [
            term("reasonSubject"),
            term("reasonPredicate"),
            term("reasonObject"),
        ];
        let read = self
            .dataset
            .point_read(move |store, _| {
                let mut tuples: Vec<[Term; 3]> = Vec::new(); // bounded: MAX_TUPLES.
                for tuple in store.quads_for_pattern(
                    None,
                    Some(term(property).as_ref()),
                    Some(anchor.as_ref().into()),
                    Some(graph.as_ref().into()),
                ) {
                    let NamedOrBlankNode::NamedNode(tuple) = tuple?.subject
                    else {
                        continue
                    };
                    let value = |property: &NamedNode| -> io::Result<Term> {
                        store
                            .quads_for_pattern(
                                Some(tuple.as_ref().into()),
                                Some(property.as_ref()),
                                None,
                                Some(graph.as_ref().into()),
                            )
                            .next()
                            .transpose()?
                            .map(|quad| quad.object)
                            .ok_or_else(|| error("incomplete scratch tuple"))
                    };
                    let Term::Literal(ordinal) = value(&term("reasonOrdinal"))?
                    else {
                        return Err(error("invalid inference ordinal"));
                    };
                    let ordinal: u64 =
                        ordinal.value().parse().map_err(error)?;
                    if ordinal > watermark || (inferred_only && ordinal == 0) {
                        continue;
                    }
                    let triple = [
                        value(&fields[0])?,
                        value(&fields[1])?,
                        value(&fields[2])?,
                    ];
                    if wanted.iter().zip(&triple).any(|(wanted, value)| {
                        wanted.as_ref().is_some_and(|wanted| wanted != value)
                    }) {
                        continue;
                    }
                    if tuples.len() == MAX_TUPLES {
                        return Ok(None);
                    }
                    tuples.push(triple);
                }
                tuples.sort_by(|a, b| {
                    a.iter().map(spelling).cmp(b.iter().map(spelling))
                });
                Ok(Some(tuples))
            })
            .await
            .map_err(error)?;
        let Some(Some(tuples)) = read else {
            return Ok(None);
        };
        let variables: Arc<[Variable]> =
            Arc::from(["s", "p", "o"].map(Variable::new_unchecked));
        Ok(Some(Rows::ready(
            tuples
                .into_iter()
                .map(|triple| {
                    QuerySolution::from((
                        variables.clone(),
                        triple.map(Some).to_vec(),
                    ))
                })
                .collect(), // bounded: MAX_TUPLES.
        )))
    }
}

/// The exact spelling of a term that a tuple keeps as a literal.
fn spelling(field: &Term) -> &str {
    match field {
        Term::Literal(value) => value.value(),
        _ => "",
    }
}
