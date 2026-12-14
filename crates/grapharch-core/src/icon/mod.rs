//! Bundled decorative icon sets; no source SVG or remote lookup.
mod bundle;
mod decorative;
mod licenses;
mod presentation;
mod shortcode;

pub(crate) use bundle::{IconArtwork, IconBundle};
pub use {
    decorative::Icon,
    licenses::{LUCIDE_LICENSE, write_licenses},
    presentation::IconPresentation,
    shortcode::IconShortcode,
};

#[cfg(test)]
mod tests;
