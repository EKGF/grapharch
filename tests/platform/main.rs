//! What depends on the operating system: Git checkouts, paths, line endings,
//! file watching, PDFs and images. Windows and macOS run only this program.

#[path = "../../crates/grapharch-render-engine/build_identity.rs"]
mod build_identity_support;
#[path = "../support/definitions.rs"]
mod definitions;
#[path = "../support/family_repository.rs"]
mod family_repository;
#[path = "../support/harbour.rs"]
mod harbour;
#[allow(dead_code, reason = "this program uses a part of it")]
#[path = "../support/output_plan.rs"]
mod output_plan;
#[path = "../support/pdf.rs"]
mod pdf;
#[allow(dead_code, unused_imports, reason = "this program uses a part of it")]
#[path = "../support/pdf_pages/mod.rs"]
mod pdf_pages;
#[path = "../support/published_files.rs"]
mod published_files;
#[path = "../support/revision_fixture.rs"]
mod revision_fixture;
#[path = "../support/site_fixture.rs"]
mod site_fixture;
#[allow(dead_code, reason = "this program uses a part of it")]
#[path = "../support/turtle.rs"]
mod turtle;

mod book_workers;
mod build_identity;
mod build_location;
mod cli_command_layout;
mod collected_images;
mod companion_pdf;
mod declared_targets;
mod hosting_package;
mod pdf_structure;
mod publication_cli;
mod python_repository_reference;
mod quick_build;
mod repository_aware_build;
mod repository_sources;
mod revision_build;
mod root_relative_images;
mod rust_source_build;
mod serve;
mod site_file_homes;
mod site_specs;
mod source_links;
mod vendored_ontologies;
mod website_git_provenance;
