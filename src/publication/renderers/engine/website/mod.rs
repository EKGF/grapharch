//! A website is an arrangement of selected logical fragments, with page and
//! navigation metadata read exclusively from the pinned documentation graph.
mod artifact;
mod assets;
mod back_to_top;
mod budget;
mod card_links;
mod catalog;
mod chapter_issues;
mod chapters;
mod documentation_header;
mod external_redirects;
mod footer_additions;
mod gallery;
mod header;
mod header_links;
mod hero_media;
mod integrated_outline;
mod interactive_svg;
mod markdown;
mod metadata;
mod navigation;
mod page;
mod page_regions;
mod project;
mod redirects;
mod reference_lookup;
mod remote_images;
mod report;
mod repository;
mod repository_area;
mod repository_footer;
mod repository_layout;
mod repository_path;
mod search;
mod shell;
mod sidebar_panel;
mod sidebar_resize;
pub(in crate::publication::renderers) mod sidebar_tree;
mod site;
mod site_bar_skin;
mod site_base;
mod site_chrome;
mod site_link;
mod site_registry;
mod smart_symbols;
mod social_card;
mod software;
mod specs_family;
mod tab_routes;
mod theme;
mod umbrella_header;

pub(in crate::publication::renderers) use {
    budget::MAX_ARTIFACTS,
    catalog::Catalog,
    site::write,
};

mod rustdoc;
