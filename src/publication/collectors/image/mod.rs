//! Image Collector Suite: HTTP and local images and the image references,
//! variants and fragments authored Markdown contains.

pub(crate) mod badge_images;
pub(crate) mod http_image;
pub(crate) mod image_fragments;
pub(crate) mod image_source;
pub(crate) mod image_variants;
pub(crate) mod local_image;
pub(crate) mod markdown_images;
pub(crate) mod semantic_images;

pub(crate) use markdown_images::{
    cached_http_image,
    default_http_image_factory,
};
pub use {
    http_image::HttpImage,
    local_image::LocalImageFile,
    markdown_images::{
        AssetCollectorFactory,
        HttpImageRequest,
        http_image_collectors,
        http_image_collectors_in,
        http_image_collectors_with_factory,
    },
};
