//! How a website delivers an allowed remote image (`ga:remoteImageDelivery`).
use anyhow::{Result, bail};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// The page links the image at its source URL, query included.
    #[default]
    Link,
    /// The image is fetched at collection and served from the website, so
    /// readers never contact the image host.
    Vendor,
}

impl Delivery {
    pub(crate) fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "link" => Self::Link,
            "vendor" => Self::Vendor,
            other => {
                bail!(
                    "ga:remoteImageDelivery must be \"link\" or \"vendor\", \
                     not {other:?}"
                )
            },
        })
    }
}
