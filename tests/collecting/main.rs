//! What the collectors read, and what they record in the knowledge graph.

#[path = "../support/definitions.rs"]
mod definitions;
#[path = "../support/family_repository.rs"]
mod family_repository;
#[path = "../support/frontmatter.rs"]
mod frontmatter;
#[path = "../support/http.rs"]
mod http;
#[path = "../support/own_process.rs"]
mod own_process;
#[path = "../support/rdf_targets.rs"]
mod rdf_targets;
#[path = "../support/recorded_images.rs"]
mod recorded_images;
#[path = "../support/revision_fixture.rs"]
mod revision_fixture;
#[path = "../support/site_fixture.rs"]
mod site_fixture;
#[allow(dead_code, reason = "this program uses a part of it")]
#[path = "../support/turtle.rs"]
mod turtle;

mod blank_node_value_order;
mod code_api;
mod code_deliverables;
mod code_module_navigation;
mod collection_terminology;
mod collectors;
mod collectors_documentation;
mod committed_receipts;
mod configured_dependencies;
mod configured_sources;
mod crate_graph;
mod data_elements;
mod diagram_notes;
mod features_documentation;
mod fletcher_pipeline;
mod large_rdf_files;
mod left_out_pages;
mod markdown_descriptions;
mod markdown_image_collection;
mod markdown_includes;
mod markdown_notations;
mod material_blocks;
mod mdbook_import;
mod mermaid_diagrams;
mod mkdocs_configuration;
mod mkdocs_import;
mod mkdocs_material_tolerance;
mod mkdocs_mistakes;
mod mkdocs_showcase;
mod ontology_copies;
mod ontology_dependencies;
mod ontology_terms;
mod owl_class_diagrams;
mod owl_collector;
mod person_collectors;
mod plantuml_pipeline;
mod python_accessors;
mod rdf_codec_syntaxes;
mod rdf_collections;
mod rdf_renderer;
mod rdf_url_charset;
mod rdf_url_media;
mod rdfs_publication;
mod remote_documentation;
mod remote_rdf_unavailable;
mod rustdoc_links;
mod shacl_class_views;
mod shacl_query_captions;
mod shacl_sparql;
mod shared_markdown_fragments;
mod skos_scheme_arrangement;
mod source_annotations;
mod source_error_paths;
mod tabular_collection;
mod unknown_graparch_terms;
mod use_case_originals;
mod use_case_packages;
