//! A host an allowlist entry matches: exact, or `*.` and a domain for any of
//! its subdomains (not the domain itself).
use anyhow::{Result, ensure};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HostPattern {
    /// Lowercase host, without the `*.` of a wildcard.
    host:     String,
    wildcard: bool,
}

impl HostPattern {
    pub(crate) fn try_new(value: &str) -> Result<Self> {
        let value = value.trim().to_ascii_lowercase();
        let (wildcard, host) = match value.strip_prefix("*.") {
            Some(host) => (true, host.to_owned()),
            None => (false, value),
        };
        ensure!(
            !host.is_empty() &&
                host.len() <= 253 &&
                host.contains('.') &&
                host.split('.').all(|label| {
                    !label.is_empty() &&
                        label.len() <= 63 &&
                        !label.starts_with('-') &&
                        !label.ends_with('-') &&
                        label
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-')
                }),
            "ga:hostPattern {host:?} must be a host name or *. and a domain"
        );
        Ok(Self { host, wildcard })
    }

    pub(crate) fn matches(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        if self.wildcard {
            host.strip_suffix(&self.host)
                .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.'))
        } else {
            host == self.host
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HostPattern;

    #[test]
    fn exact_and_wildcard_hosts() {
        let exact = HostPattern::try_new("images.unsplash.com").unwrap();
        assert!(exact.matches("images.unsplash.com"));
        assert!(exact.matches("IMAGES.unsplash.com"));
        assert!(!exact.matches("evil-images.unsplash.com"));
        assert!(!exact.matches("images.unsplash.com.evil.org"));
        let wildcard = HostPattern::try_new("*.example.org").unwrap();
        assert!(wildcard.matches("cdn.example.org"));
        assert!(wildcard.matches("a.b.example.org"));
        assert!(!wildcard.matches("example.org"));
        assert!(!wildcard.matches("badexample.org"));
        for bad in [
            "",
            "*",
            "*.",
            "localhost",
            "a..b",
            "-a.org",
            "a b.org",
            "*.*.org",
        ] {
            assert!(HostPattern::try_new(bad).is_err(), "{bad}");
        }
    }
}
