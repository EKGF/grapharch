//! Where a rendered specification edition is published within the website.
use anyhow::{Result, ensure};

/// A website-relative directory holding an edition's `index.html`, such as
/// `specs/dprod/specification/`: nonempty relative segments ending in `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EditionRoute(String);

impl EditionRoute {
    pub(crate) fn try_new(route: &str) -> Result<Self> {
        ensure!(
            route.len() <= 512 &&
                route.ends_with('/') &&
                route[..route.len() - 1].split('/').all(Self::segment),
            "edition route {route:?} must be relative path segments ending in \
             /"
        );
        Ok(Self(route.to_owned()))
    }

    /// Whether `value` is one safe path segment.
    pub(crate) fn segment(value: &str) -> bool {
        !value.is_empty() &&
            value.len() <= 128 &&
            value != "." &&
            value != ".." &&
            value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)
            })
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }

    /// The link from the page at website route `from` to this edition.
    pub(crate) fn href_from(&self, from: &str) -> String {
        format!(
            "{}{}index.html",
            "../".repeat(from.matches('/').count()),
            self.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::EditionRoute;

    #[test]
    fn links_relative_to_the_referring_page() {
        let route =
            EditionRoute::try_new("specs/dprod/specification/").unwrap();
        assert_eq!(
            route.href_from("specs/"),
            "../specs/dprod/specification/index.html"
        );
        assert_eq!(
            route.href_from(""),
            "specs/dprod/specification/index.html"
        );
    }

    #[test]
    fn rejects_unsafe_routes() {
        for route in ["", "/specs/", "specs", "specs/../x/", "specs//x/"] {
            assert!(EditionRoute::try_new(route).is_err(), "{route}");
        }
    }
}
