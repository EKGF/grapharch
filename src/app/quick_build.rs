//! Zero-configuration entry point using the shared collection and publication
//! stages.
mod brand_assets;
mod claim;
mod data_chapter;
mod definitions;
mod discover;
mod document;
mod edition;
mod file_placement;
mod folder_groups;
mod generated_names;
mod hints;
mod imported;
mod model_routes;
mod ontology_home;
mod ontology_membership;
mod ontology_provenance;
mod ontology_specs;
mod ontology_summary;
mod outputs;
mod overlay;
mod overview;
mod pdf_grouping;
mod permalinks;
pub(crate) mod pinned;
mod plain;
mod planned;
mod prefix_issues;
mod project_home;
mod published;
mod rdf_pages;
mod rdf_things;
mod request;
mod subproject;
mod targets;
mod term_pages;
mod unusable_resources;
mod use_case_files;

pub(in crate::app) use request::references;
pub(crate) use {
    claim::output_claim,
    data_chapter::{ConfiguredSpecifications, DataSources},
    discover::is_configured,
    imported::ImportedHints,
    ontology_specs::HostSite,
    pdf_grouping::PdfPolicy,
    published::BuiltSite,
    unusable_resources::{CollectedData, WEBSITE_DEFINITIONS},
};
pub use {
    request::{BuildOptions, BuildRequest},
    targets::TargetSelector,
};

use crate::registry::collectors::graph_source;
