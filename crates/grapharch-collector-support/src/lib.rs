//! Collector support: helpers shared by the collector suites (source
//! inputs, blank-node labelling, module hints, reference facts, diagram
//! bindings). Not a suite.

pub mod blank_nodes;
pub mod content_terms;
pub mod diagram_bindings;
pub mod hashing_reader;
pub mod module_hints;
pub mod oversized;
pub mod rdf_contribution;
pub mod reference_facts;
mod reference_lines;
pub mod restated;
pub mod retained_text;
pub mod source;
pub mod source_part;
mod tracked_files;
pub mod unusable_resources;
