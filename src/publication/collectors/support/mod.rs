//! Collector support: helpers shared by the collector suites (source
//! inputs, blank-node labelling, module hints, reference facts, diagram
//! bindings). Not a suite.

pub(crate) mod blank_nodes;
pub(crate) mod diagram_bindings;
pub(crate) mod hashing_reader;
pub(crate) mod module_hints;
pub(crate) mod reference_facts;
pub(crate) mod source;
