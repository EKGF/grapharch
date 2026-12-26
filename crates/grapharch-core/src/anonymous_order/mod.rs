//! Repeated anonymous RDF values are arranged by their content: `sh:order`
//! first, then their `sh:name`/`sh:message` text, then a digest of their
//! canonical description. Skolem identities depend on the source revision and
//! parser encounter order, so they never decide presentation order.

mod key;
mod limit;
mod order;

pub use {
    limit::ExpressionLimit,
    order::{AnonymousOrder, MAX_DEPTH, MAX_FACTS},
};
