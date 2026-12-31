//! The pages of a website: their layout, navigation, figures and links.

#[path = "../support/definitions.rs"]
mod definitions;
#[path = "../support/family_repository.rs"]
mod family_repository;
#[path = "../support/frontmatter.rs"]
mod frontmatter;
#[path = "../support/http.rs"]
mod http;
#[allow(dead_code, unused_imports, reason = "this program uses a part of it")]
#[path = "../support/pdf_pages/mod.rs"]
mod pdf_pages;
#[path = "../support/revision_fixture.rs"]
mod revision_fixture;
#[path = "../support/site_fixture.rs"]
mod site_fixture;
#[path = "../support/mod.rs"]
mod specification_assertions;
#[path = "../../examples/support/mod.rs"]
mod support;
#[allow(dead_code, reason = "this program uses a part of it")]
#[path = "../support/turtle.rs"]
mod turtle;

mod abbreviation_collector;
mod abbreviation_presentation;
mod authored_use_cases;
mod back_to_top;
mod catalogue_examples;
mod chapters;
mod code_examples;
mod configured_chapters;
mod contributor_order;
mod darkable_diagrams;
mod defined_by_presentation;
mod ekgf_product_shell;
mod ekgf_site_theme;
mod explicit_anchors;
mod family_menu;
mod family_root;
mod family_row;
mod footer_navigation;
mod footnotes;
mod image_budget;
mod image_variants;
mod inline_icons;
mod interactive_svg;
mod marketing_pages;
mod maturity_documentor;
mod maturity_website;
mod namespace_display;
mod normative_keywords;
mod package_registries;
mod pages_navigation;
mod product_logo;
mod project_presentation;
mod project_section_presentations;
mod project_website;
mod remote_image_unavailable;
mod repository_showcase;
mod repository_site_design;
mod semantic_figures;
mod showcase_family;
mod showcase_family_figures;
mod showcase_family_targets;
mod showcases;
mod site_header_version;
mod site_issues;
mod site_use_cases;
mod specification_controls;
mod specification_headings;
mod specification_page_routes;
mod term_tables;
mod thing_pages;
mod website_asset_budget;
mod website_breadcrumbs;
mod website_catalog_queries;
mod website_color_scheme;
mod website_header;
mod website_home_navigation;
mod website_metadata;
mod website_navigation;
mod website_route_aliases;
mod website_search;
mod website_shell_identity;
mod website_sibling_sites;
mod website_site_chrome;
mod website_source_selection;
mod website_table_columns;
mod website_theme;
mod website_theme_selection;
mod website_theme_tokens;
