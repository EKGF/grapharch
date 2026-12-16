//! The statement pattern of an RDF4J `GET` read, answered from the store's
//! indexes.
use {
    anyhow::{Result, bail},
    oxigraph::store::{QuadIter, Store},
    oxrdf::{GraphName, NamedNode, NamedOrBlankNode, Term},
    std::{collections::HashMap, str::FromStr},
};
/// The bound positions of one read; an unbound position matches any term.
pub(super) struct StatementPattern {
    subject:   Option<NamedOrBlankNode>,
    predicate: Option<NamedNode>,
    object:    Option<Term>,
    graph:     Option<GraphName>,
}
impl StatementPattern {
    /// Decodes the `subj`, `pred`, `obj` and `context` request parameters,
    /// each an N-Triples term; `context=null` names the default graph.
    pub(super) fn parse(params: &HashMap<String, String>) -> Result<Self> {
        let term = |name: &str| -> Result<Option<Term>> {
            params
                .get(name)
                .map(|v| Term::from_str(v).map_err(anyhow::Error::from))
                .transpose()
        };
        let subject = match term("subj")? {
            None => None,
            Some(Term::NamedNode(n)) => Some(n.into()),
            Some(Term::BlankNode(b)) => Some(b.into()),
            Some(other) => bail!("subject {other} is not a resource"),
        };
        let predicate = match term("pred")? {
            None => None,
            Some(Term::NamedNode(n)) => Some(n),
            Some(other) => bail!("predicate {other} is not an IRI"),
        };
        let graph = match params.get("context").map(String::as_str) {
            None => None,
            Some("null") => Some(GraphName::DefaultGraph),
            Some(_) => {
                match term("context")? {
                    Some(Term::NamedNode(n)) => Some(n.into()),
                    Some(Term::BlankNode(b)) => Some(b.into()),
                    other => bail!("context {other:?} is not a graph name"),
                }
            },
        };
        Ok(Self { subject, predicate, object: term("obj")?, graph })
    }

    /// The matching statements, read through the store's indexes.
    pub(super) fn read(&self, store: &Store) -> QuadIter<'_> {
        store.quads_for_pattern(
            self.subject.as_ref().map(Into::into),
            self.predicate.as_ref().map(Into::into),
            self.object.as_ref().map(Into::into),
            self.graph.as_ref().map(Into::into),
        )
    }
}
