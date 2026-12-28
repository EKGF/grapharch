//! GraphArch's own documentation, its ontology and its showcases.

#[path = "../support/definitions.rs"]
mod definitions;
#[path = "../support/family_repository.rs"]
mod family_repository;
#[path = "../support/family_showcase.rs"]
mod family_showcase;
#[path = "../support/page_parts.rs"]
mod page_parts;
#[path = "../support/recorded_images.rs"]
mod recorded_images;
#[path = "../support/revision_fixture.rs"]
mod revision_fixture;
#[path = "../support/mod.rs"]
mod specification_assertions;
#[allow(dead_code, reason = "this program uses a part of it")]
#[path = "../support/turtle.rs"]
mod turtle;

mod authority_governance;
mod dprod_showcase;
mod live_showcases;
mod ontology_family;
mod ontology_specification;
mod publication_ontology;
mod self_documentation;
mod showcase_gallery;
mod specification_sidebar;
mod taxonomy_use_case_showcases;
mod w3c_specification;
