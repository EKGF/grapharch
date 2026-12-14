//! One allowlist entry: a host pattern and an optional path prefix.
use {
    super::HostPattern,
    anyhow::{Result, ensure},
    url::Url,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoteImageSource {
    host:        HostPattern,
    path_prefix: Option<String>,
}

impl RemoteImageSource {
    pub(crate) fn try_new(
        host: &str,
        path_prefix: Option<&str>,
    ) -> Result<Self> {
        if let Some(prefix) = path_prefix {
            ensure!(
                prefix.starts_with('/') &&
                    prefix.len() <= 512 &&
                    !prefix.contains(['?', '#', '\\']) &&
                    !prefix.split('/').any(|part| part == ".."),
                "ga:pathPrefix {prefix:?} must be an absolute URL path"
            );
        }
        Ok(Self {
            host:        HostPattern::try_new(host)?,
            path_prefix: path_prefix.map(str::to_owned),
        })
    }

    /// Whether `url` is an HTTPS image URL this entry allows.
    pub(crate) fn allows(&self, url: &Url) -> bool {
        url.scheme() == "https" &&
            url.username().is_empty() &&
            url.password().is_none() &&
            url.port().is_none() &&
            url.host_str().is_some_and(|host| self.host.matches(host)) &&
            self.path_prefix
                .as_deref()
                .is_none_or(|prefix| url.path().starts_with(prefix))
    }
}

#[cfg(test)]
mod tests {
    use {super::RemoteImageSource, url::Url};

    #[test]
    fn path_prefix_and_scheme() {
        let source =
            RemoteImageSource::try_new("images.unsplash.com", Some("/photo-"))
                .unwrap();
        let ok = Url::parse("https://images.unsplash.com/photo-1?w=1200&q=80")
            .unwrap();
        assert!(source.allows(&ok));
        for bad in [
            "http://images.unsplash.com/photo-1",
            "https://images.unsplash.com/other/1",
            "https://user@images.unsplash.com/photo-1",
            "https://images.unsplash.com:8443/photo-1",
        ] {
            assert!(!source.allows(&Url::parse(bad).unwrap()), "{bad}");
        }
        assert!(RemoteImageSource::try_new("a.org", Some("x/")).is_err());
        assert!(RemoteImageSource::try_new("a.org", Some("/a/../b")).is_err());
    }
}
