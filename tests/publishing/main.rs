//! Publications: PDFs, editions, targets, builds and quality reports.

#[path = "../support/commons_acceptance/mod.rs"]
mod commons_acceptance_support;
#[path = "../support/definitions.rs"]
mod definitions;
#[path = "../support/dprod_header.rs"]
mod dprod_header;
#[path = "../support/family_repository.rs"]
mod family_repository;
#[path = "../support/frontmatter.rs"]
mod frontmatter;
#[path = "../support/http.rs"]
mod http;
#[path = "../support/pdf_pages/mod.rs"]
mod pdf_pages;
#[path = "../support/revision_fixture.rs"]
mod revision_fixture;
#[path = "../support/showcase_rdf.rs"]
mod showcase_rdf;
#[allow(dead_code, reason = "this program uses a part of it")]
#[path = "../support/turtle.rs"]
mod turtle;

mod assembly;
mod asset_selection_profile;
mod asset_selection_scale;
mod build_policy;
mod commons_acceptance;
mod commons_showcase;
mod dataset_lifecycle;
mod dataset_scale;
mod documentable_things_navigation;
mod documentors;
mod dprod_editions;
mod family_builds;
mod family_data_mistakes;
mod family_pdf_edition;
mod family_undelivered_source;
mod fibo_showcase;
mod gallery_verification;
mod live_dprod;
mod paired_pdf;
mod pdf_presentation;
mod pdf_themes;
mod publication_definitions;
mod publication_inventory;
mod publication_preamble;
mod publication_provenance;
mod publishing;
mod quality_presentation;
mod quality_review;
mod quality_variants;
mod renderer_definitions;
mod scope_resolution;
mod snapshot_queries;
mod standards_profiles;
mod target_composition;
mod target_plans;
mod unofficial_copy;
mod writer_channel;
