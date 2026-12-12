//! The handle of one resolved publication plan, the Render stage's input.
use oxrdf::NamedNode;

/// An immutable resolved plan, usable after later planning replaces the target
/// head.
#[derive(Clone, Debug)]
pub struct ResolvedPlan {
    /// Stable publication plan identity.
    pub id:       NamedNode,
    /// Snapshot of exactly the committed plan contribution.
    pub snapshot: NamedNode,
}
