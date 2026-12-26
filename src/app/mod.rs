//! The application: builds, galleries, showcases, hosting and the MCP server,
//! which orchestrate the stages.

pub(crate) mod build_output;
pub(crate) mod gallery;
pub(crate) mod graph_placement;
pub mod hosting;
pub(crate) mod mcp;
pub mod ontology_family;
pub(crate) mod ontology_specification;
pub(crate) mod own_ontology;
pub(crate) mod project_directory;
pub mod quick_build;
pub mod revision_build;
pub mod serve;
pub(crate) mod showcase_configuration;
pub mod showcases;
pub(crate) mod showcases_mkdocs;
pub(crate) mod showcases_repository;
pub(crate) mod showcases_revision;
pub(crate) mod showcases_semantic;
pub mod website;
