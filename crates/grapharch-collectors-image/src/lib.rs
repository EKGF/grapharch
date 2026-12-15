//! Image Collector Suite: HTTP and local images and the image references,
//! variants and fragments authored Markdown contains.

pub mod badge_images;
pub(crate) mod http_image;
pub mod image_fragments;
pub(crate) mod image_source;
pub mod image_variants;
pub(crate) mod local_image;
pub mod markdown_images;
pub mod semantic_images;

pub use {
    badge_images::BadgeImage,
    http_image::HttpImage,
    local_image::LocalImageFile,
    markdown_images::{
        AssetCollectorFactory,
        HttpImageRequest,
        cached_http_image,
        default_http_image_factory,
        http_image_collectors,
        http_image_collectors_in,
        http_image_collectors_with_factory,
    },
};
