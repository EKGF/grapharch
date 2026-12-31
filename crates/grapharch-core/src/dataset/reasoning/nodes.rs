//! Blank nodes of the sources, for the engine.
//!
//! Collection gives each blank node a name, so that it stays the same node in
//! every graph. The engine has to know that it is a blank node: a shape can
//! ask for one, and a report never gives such a name to a reader.
use oxrdf::{BlankNode, NamedNode, NamedOrBlankNode, Quad, Term};

/// How collection starts the name of a blank node.
const SKOLEM: &str = "urn:grapharch:skolem:";
/// How the label of such a node starts, so that no other label is one.
const LABEL: &str = "skolem";

/// The blank node that `node` stands for, if collection named one.
fn blank(node: &NamedNode) -> Option<BlankNode> {
    let digest = node.as_str().strip_prefix(SKOLEM)?;
    BlankNode::new(format!("{LABEL}{digest}")).ok()
}

/// The name that collection gave `node`, if it did.
fn named(node: &BlankNode) -> Option<NamedNode> {
    let digest = node.as_str().strip_prefix(LABEL)?;
    NamedNode::new(format!("{SKOLEM}{digest}")).ok()
}

/// `quad` with the blank nodes that the source wrote.
pub(super) fn as_written(mut quad: Quad) -> Quad {
    if let NamedOrBlankNode::NamedNode(node) = &quad.subject &&
        let Some(node) = blank(node)
    {
        quad.subject = node.into();
    }
    if let Term::NamedNode(node) = &quad.object &&
        let Some(node) = blank(node)
    {
        quad.object = node.into();
    }
    quad
}

/// `quad` with the names that the dataset has for blank nodes of a source.
pub(super) fn as_stored(mut quad: Quad) -> Quad {
    if let NamedOrBlankNode::BlankNode(node) = &quad.subject &&
        let Some(node) = named(node)
    {
        quad.subject = node.into();
    }
    if let Term::BlankNode(node) = &quad.object &&
        let Some(node) = named(node)
    {
        quad.object = node.into();
    }
    quad
}
