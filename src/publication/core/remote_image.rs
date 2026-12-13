//! Remote images from an explicit allowlist of hosts (`ga:remoteImageSource`),
//! like Next.js `images.remotePatterns`. Nothing is fetched or linked from a
//! host the profile or its theme lineage does not declare.
mod cache;
mod delivery;
mod host_pattern;
mod policy;
mod source;

pub use cache::{CacheMode, RemoteImageCache};
pub(crate) use {
    delivery::Delivery,
    host_pattern::HostPattern,
    policy::RemoteImagePolicy,
    source::RemoteImageSource,
};
