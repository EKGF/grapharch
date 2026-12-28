//! The class diagram of an ontology term: a bounded OWL neighbourhood read
//! from the knowledge graph, with the assertion or inference behind each fact,
//! as typed publication content. The vocabulary documentors write it and the
//! OWL Class Diagram Renderer Suite draws it.
mod axiom_plan;
mod constraint_projection;
mod constraints;
mod context;
mod context_read;
mod datatype;
mod display;
mod escape;
mod expression;
mod expression_label;
mod generalization;
mod kind;
mod label_lines;
mod labels;
mod layout;
pub mod legend;
mod metaclass;
mod model;
mod multiplicity;
mod ontology;
mod origin;
mod plantuml_source;
mod policy;
mod projection;
mod property_declaration;
mod read;
mod restriction;
mod shacl_class_view;
mod shorthand;
mod siblings;
mod sources;
pub mod svg;
mod text_size;
mod union_domain;
mod verbalization;

pub(crate) use legend::LANGUAGE;
pub use {
    kind::NodeKind,
    model::{Diagram, Edge, Node},
    policy::ClassDiagrams,
    projection::Projection,
    read::{Views, append},
    text_size::TextSize,
};

#[cfg(test)]
mod query_work_tests;
