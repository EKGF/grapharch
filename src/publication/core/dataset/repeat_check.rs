//! Whether a repeated contribution for the same input revision differs from
//! the active one, by indexed lookups that grow linearly with the content.
//!
//! Each staged graph records its attempt and its original graph name. Two
//! attempts agree when every triple of each staged graph is in a staged
//! graph of the other attempt with the same original graph name.
use {
    super::{Attempt, CONTROL, backend::Transaction},
    crate::publication::core::namespace::term,
    oxrdf::{GraphNameRef, NamedNode, NamedOrBlankNode, Quad, QuadRef, Term},
    std::io,
};

impl Attempt {
    /// Whether this attempt's content differs from that of `previous`.
    pub(super) fn differs_from(
        &self,
        transaction: &Transaction<'_, '_>,
        previous: &NamedNode,
    ) -> io::Result<bool> {
        Ok(!(contained(transaction, &self.id, previous)? &&
            contained(transaction, previous, &self.id)?))
    }
}

/// Whether every staged triple of attempt `from` is staged by attempt `into`
/// under the same original graph name.
fn contained(
    transaction: &Transaction<'_, '_>,
    from: &NamedNode,
    into: &NamedNode,
) -> io::Result<bool> {
    let control = NamedNode::new_unchecked(CONTROL);
    for staged in transaction.quads_for_pattern(
        None,
        Some(term("attempt").as_ref()),
        Some(from.as_ref().into()),
        Some(control.as_ref().into()),
    ) {
        let NamedOrBlankNode::NamedNode(graph) = staged?.subject else {
            return Err(io::Error::other("staged graph must be an IRI"));
        };
        let original = original(transaction, &graph)?;
        let candidates = staged_as(transaction, into, &original)?;
        for quad in transaction.quads_for_pattern(
            None,
            None,
            None,
            Some(graph.as_ref().into()),
        ) {
            if !in_any(transaction, &quad?, &candidates)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The original graph name a staged graph records.
fn original(
    transaction: &Transaction<'_, '_>,
    graph: &NamedNode,
) -> io::Result<Term> {
    transaction
        .quads_for_pattern(
            Some(graph.as_ref().into()),
            Some(term("original").as_ref()),
            None,
            Some(NamedNode::new_unchecked(CONTROL).as_ref().into()),
        )
        .next()
        .transpose()?
        .map(|quad| quad.object)
        .ok_or_else(|| io::Error::other("staged graph has no original name"))
}

/// The graphs attempt `attempt` staged for `original`.
fn staged_as(
    transaction: &Transaction<'_, '_>,
    attempt: &NamedNode,
    original: &Term,
) -> io::Result<Vec<NamedNode>> {
    let control = NamedNode::new_unchecked(CONTROL);
    // bounded: an attempt stages one graph per original name.
    let mut graphs = Vec::new();
    for staged in transaction.quads_for_pattern(
        None,
        Some(term("original").as_ref()),
        Some(original.as_ref()),
        Some(control.as_ref().into()),
    ) {
        let NamedOrBlankNode::NamedNode(graph) = staged?.subject else {
            continue
        };
        if transaction.contains(QuadRef::new(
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

fn in_any(
    transaction: &Transaction<'_, '_>,
    quad: &Quad,
    graphs: &[NamedNode],
) -> io::Result<bool> {
    for graph in graphs {
        if transaction.contains(QuadRef::new(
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
