//! What only runs the `grapharch` command. No test here uses a crate of the
//! workspace, which keeps this program small and quick to link.

#[path = "../support/family_repository.rs"]
mod family_repository;
#[path = "../support/frontmatter.rs"]
mod frontmatter;
#[path = "../support/harbour.rs"]
mod harbour;
#[path = "../support/http.rs"]
mod http;
#[path = "../support/output_plan.rs"]
mod output_plan_support;
#[path = "../support/page_words.rs"]
mod page_words;
#[path = "../support/rdf_targets.rs"]
mod rdf_targets;
#[path = "../support/revision_fixture.rs"]
mod revision_fixture;
#[path = "../support/site_fixture.rs"]
mod site_fixture;

mod annotation_gaps;
mod architecture_diagram;
mod authored_use_case_mistakes;
mod authority_configuration;
mod build_again;
mod build_edition;
mod build_graph;
mod class_diagram_switch;
mod code_internal_references;
mod configuration_overlay;
mod data_by_configuration;
mod discovery_by_configuration;
mod docusaurus_discovery;
mod earlier_specifications;
mod ekgid_check;
mod ekgid_command;
mod example_websites;
mod family_statement;
mod imported_site_hints;
mod large_code_reference;
mod large_site;
mod lenient_build;
mod license_pages;
mod link_lines;
mod loose_source_files;
mod mandatory_reasoning;
mod many_typst_drawings;
mod mdx_pages;
mod missing_sources;
mod mkdocs_material_parity;
mod network_access;
mod odd_rdf_files;
mod offline_network;
mod ontology_aliases;
mod ontology_declarations;
mod ontology_downloads;
mod output_plan;
mod output_takeover;
mod overlay_pdf_opt_out;
mod own_address_links;
mod page_addresses;
mod page_and_resource;
mod part_order;
mod pdf_granularity;
mod project_directory;
mod project_home_pages;
mod pull_request_previews;
mod quality_issue_budget;
mod quality_link_placement;
mod rdf_renderer_failures;
mod reference_subject_bound;
mod registry_links;
mod renderers_documentation;
mod repeatable_output;
mod rustdoc_external_links;
mod rustdoc_prose_links;
mod rustdoc_scope_links;
mod sidebar_consistency;
mod site_address;
mod site_dataset_index;
mod site_datasets;
mod site_hints;
mod site_models;
mod site_ontologies;
mod site_schemas;
mod site_sibling_terms;
mod site_slug_collisions;
mod site_stable_routes;
mod smallest_repositories;
mod source_heading_anchors;
mod source_line_breaks;
mod source_prefix_limit;
mod specification_links;
mod specification_names;
mod stable_ids;
mod standard_theme_overlay;
mod stated_parents;
mod svg_external_styles;
mod unofficial_copy;
mod unreadable_sources;
mod unusable_resources;
mod use_case_authored;
mod use_case_broader;
mod use_case_contributions;
mod use_case_limits;
mod use_case_lists;
mod use_case_objects;
mod use_case_overviews;
mod use_case_profile_limits;
mod use_case_profiles;
mod use_case_sections;
mod use_case_sentences;
mod use_case_story_texts;
mod use_case_terms;
mod version_aliases;
mod website_address;
mod worker_pinning;
