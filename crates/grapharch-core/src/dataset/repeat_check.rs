//! Whether a repeated contribution for the same input revision differs from
//! the active one, by indexed lookups that grow linearly with the content.
//!
//! Each staged graph records its attempt and its original graph name. Two
//! attempts agree when every triple of each staged graph is in a staged
//! graph of the other attempt with the same original graph name.
use {
    super::{Attempt, CONTROL, backend::Transaction},
    crate::namespace::term,
    oxrdf::{
        GraphNameRef,
        NamedNode,
        NamedNodeRef,
        NamedOrBlankNode,
        Quad,
        QuadRef,
        Term,
        TermRef,
    },
    std::{cell::Cell, io},
};

impl Attempt {
    /// Whether this attempt's content differs from that of `previous`.
    pub(super) fn differs_from(
        &self,
        transaction: &Transaction<'_, '_>,
        previous: &NamedNode,
    ) -> io::Result<bool> {
        Comparison::new(transaction).differ(&self.id, previous)
    }
}

/// One comparison of two attempts, and what it cost.
struct Comparison<'t, 'a, 'store> {
    transaction: &'t Transaction<'a, 'store>,
    /// Statements read and statements looked up.
    reads:       Cell<u64>,
}

impl<'t, 'a, 'store> Comparison<'t, 'a, 'store> {
    fn new(transaction: &'t Transaction<'a, 'store>) -> Self {
        Self { transaction, reads: Cell::new(0) }
    }

    fn count(&self) { self.reads.set(self.reads.get() + 1); }

    fn differ(&self, one: &NamedNode, other: &NamedNode) -> io::Result<bool> {
        Ok(!(self.contained(one, other)? && self.contained(other, one)?))
    }

    fn contains(&self, quad: QuadRef<'_>) -> io::Result<bool> {
        self.count();
        self.transaction.contains(quad)
    }

    /// The statements of the control graph with `predicate` and `object`.
    fn controls(
        &self,
        predicate: &NamedNode,
        object: TermRef<'_>,
    ) -> impl Iterator<Item = io::Result<Quad>> {
        self.transaction
            .quads_for_pattern(
                None,
                Some(predicate.as_ref()),
                Some(object),
                Some(NamedNodeRef::new_unchecked(CONTROL).into()),
            )
            .inspect(|_| self.count())
    }

    /// Whether every staged triple of attempt `from` is staged by attempt
    /// `into` under the same original graph name.
    fn contained(
        &self,
        from: &NamedNode,
        into: &NamedNode,
    ) -> io::Result<bool> {
        for staged in self.controls(&term("attempt"), from.as_ref().into()) {
            let NamedOrBlankNode::NamedNode(graph) = staged?.subject else {
                return Err(io::Error::other("staged graph must be an IRI"));
            };
            let original = self.original(&graph)?;
            let candidates = self.staged_as(into, &original)?;
            for quad in self.transaction.quads_for_pattern(
                None,
                None,
                None,
                Some(graph.as_ref().into()),
            ) {
                self.count();
                if !self.in_any(&quad?, &candidates)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// The original graph name a staged graph records.
    fn original(&self, graph: &NamedNode) -> io::Result<Term> {
        self.count();
        self.transaction
            .quads_for_pattern(
                Some(graph.as_ref().into()),
                Some(term("original").as_ref()),
                None,
                Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
            )
            .next()
            .transpose()?
            .map(|quad| quad.object)
            .ok_or_else(|| {
                io::Error::other("staged graph has no original name")
            })
    }

    /// The graphs attempt `attempt` staged for `original`.
    fn staged_as(
        &self,
        attempt: &NamedNode,
        original: &Term,
    ) -> io::Result<Vec<NamedNode>> {
        let control = NamedNode::new_unchecked(CONTROL);
        // bounded: an attempt stages one graph per original name.
        let mut graphs = Vec::new();
        for staged in self.controls(&term("original"), original.as_ref()) {
            let NamedOrBlankNode::NamedNode(graph) = staged?.subject else {
                continue
            };
            if self.contains(QuadRef::new(
                &graph,
                term("attempt").as_ref(),
                attempt,
                GraphNameRef::NamedNode(control.as_ref()),
            ))? {
                graphs.push(graph);
            }
        }
        Ok(graphs)
    }

    fn in_any(&self, quad: &Quad, graphs: &[NamedNode]) -> io::Result<bool> {
        for graph in graphs {
            if self.contains(QuadRef::new(
                &quad.subject,
                &quad.predicate,
                &quad.object,
                GraphNameRef::NamedNode(graph.as_ref()),
            ))? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests;
