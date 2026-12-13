//! Read pinned SHACL constraints for class-diagram enrichment.
pub(crate) mod read;
use oxrdf::{NamedNode, Term};
const SH: &str = "http://www.w3.org/ns/shacl#";

pub(crate) struct Property {
    pub(crate) id:    NamedNode,
    pub(crate) paths: Vec<Term>, /* bounded: at most sixty-four facts per
                                  * property shape. */
    pub(crate) facts: Vec<(NamedNode, Term)>,
}
pub(crate) struct Shape {
    pub(crate) id:         NamedNode,
    pub(crate) properties: Vec<Property>, /* bounded: thirty-two property
                                           * shapes. */
}
