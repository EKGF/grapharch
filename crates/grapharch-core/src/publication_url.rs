//! The deployed URL of a revision build's output root, a trusted build
//! input.
use {
    anyhow::{Result, anyhow, ensure},
    oxrdf::NamedNode,
    url::Url,
};

const REQUIREMENT: &str = "an absolute HTTP(S) directory URL ending in /, \
                           without credentials, query or fragment";

/// The deployed URL of a revision build's output root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicationUrl(Url);

impl PublicationUrl {
    /// Accept only an absolute HTTP(S) directory URL without credentials,
    /// query or fragment.
    pub fn try_new(value: &str) -> Result<Self> {
        let url = Url::parse(value).map_err(|error| {
            anyhow!("publication URL {value:?} must be {REQUIREMENT}: {error}")
        })?;
        ensure!(
            matches!(url.scheme(), "https" | "http") &&
                url.host_str().is_some() &&
                url.username().is_empty() &&
                url.password().is_none() &&
                url.query().is_none() &&
                url.fragment().is_none() &&
                url.path().ends_with('/'),
            "publication URL {value:?} must be {REQUIREMENT}"
        );
        Ok(Self(url))
    }

    /// The directory `value`, written with or without its final slash.
    pub fn of_directory(value: &str) -> Result<Self> {
        if value.ends_with('/') {
            Self::try_new(value)
        } else {
            Self::try_new(&format!("{value}/"))
        }
    }

    /// The URL text.
    pub fn as_str(&self) -> &str { self.0.as_str() }

    /// Where a target publishes `destination` beneath this URL: the
    /// directory of an HTML entry point, or `document`, the named file a
    /// PDF-only target owns there.
    pub fn this_version(
        &self,
        destination: &str,
        document: Option<&str>,
    ) -> Result<NamedNode> {
        ensure!(
            destination
                .split('/')
                .all(|segment| !matches!(segment, "" | "." | "..")),
            "target destination {destination:?} must be a relative directory \
             without empty, dot or traversal segments"
        );
        let mut url = self.0.clone();
        url.path_segments_mut()
            .map_err(|()| anyhow!("publication URL cannot have a path"))?
            .pop_if_empty()
            .extend(destination.split('/'))
            .push("");
        Self(url).entry(document)
    }

    /// What a target publishes in this very directory: the directory of an
    /// HTML entry point, or `document`, the named file a PDF-only target
    /// owns there.
    pub fn entry(&self, document: Option<&str>) -> Result<NamedNode> {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .map_err(|()| anyhow!("publication URL cannot have a path"))?
            .pop_if_empty()
            .push(document.unwrap_or_default());
        Ok(NamedNode::new(url.as_str())?)
    }
}

impl AsRef<Url> for PublicationUrl {
    fn as_ref(&self) -> &Url { &self.0 }
}

impl From<&PublicationUrl> for NamedNode {
    fn from(url: &PublicationUrl) -> Self {
        // A parsed absolute HTTP(S) URL is an IRI.
        Self::new_unchecked(url.as_str())
    }
}

impl std::str::FromStr for PublicationUrl {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> { Self::try_new(value) }
}

impl std::fmt::Display for PublicationUrl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests;
