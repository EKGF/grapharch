//! Authored website link targets, independent of where the site is deployed.
//!
//! An absolute URL renders unchanged. Any other authored target is relative to
//! the website root and renders behind each page's relative root prefix, so it
//! follows the hosting mount without naming it. Host-relative paths would name
//! the mount and are rejected, as are targets that could leave the website.
use {
    super::{site_base::SiteBases, stated_links::StatedLink},
    anyhow::{Context, Result, bail, ensure},
    grapharch_core::href::Href,
};

/// Absolute URL schemes a header link may use.
pub(super) const HEADER_SCHEMES: &[&str] = &["http", "https"];
/// Absolute URL schemes a navigation entry may use.
pub(super) const NAVIGATION_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// A validated link target of a header link, navigation entry or page route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SiteLink {
    target:    String,
    placement: Placement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    /// An absolute URL with a permitted scheme.
    Absolute,
    /// A path, optionally with query and fragment, below the website root.
    Root,
    /// A fragment of the current page.
    Fragment,
}

impl SiteLink {
    /// A website page route, root-relative by construction.
    pub fn page(route: String) -> Self {
        Self { target: route, placement: Placement::Root }
    }

    /// The element `id` of every page.
    pub fn anchor(id: &str) -> Self {
        Self {
            target:    format!("#{id}"),
            placement: Placement::Fragment,
        }
    }

    /// Validates an authored target of a link `kind` permitting `schemes`.
    /// An absolute URL beneath one of the website's own `bases` is a page of
    /// this website and renders relative to the linking page. A link to this
    /// website is kept with `bases`, to be checked once it is written.
    pub fn authored(
        value: &str,
        schemes: &[&str],
        kind: &'static str,
        bases: &SiteBases,
    ) -> Result<Self> {
        let link = Self::parse(value, schemes, kind, bases)?;
        if link.placement == Placement::Root {
            bases
                .stated
                .add(StatedLink { target: link.target.clone(), kind });
        }
        Ok(link)
    }

    fn parse(
        value: &str,
        schemes: &[&str],
        kind: &str,
        bases: &SiteBases,
    ) -> Result<Self> {
        ensure!(
            !value.is_empty() && !value.chars().any(char::is_control),
            "{kind} URL is empty or contains control characters"
        );
        let placement = match Href::parse(value)
            .with_context(|| format!("{kind} URL {value} is invalid"))?
        {
            Href::Absolute(url) => {
                ensure!(
                    schemes.contains(&url.scheme()),
                    "{kind} URL {value} must use {} or be relative to the \
                     website root",
                    schemes.join(", ")
                );
                if let Some(local) = bases.localize(&url) {
                    if local.is_empty() {
                        return Ok(Self::page(local));
                    }
                    return Self::parse(
                        &local,
                        schemes,
                        kind,
                        &SiteBases::default(),
                    );
                }
                Placement::Absolute
            },
            Href::Fragment => Placement::Fragment,
            Href::HostRelative => {
                bail!(
                    "{kind} URL {value} depends on the host's mount point; \
                     use a URL relative to the website root"
                )
            },
            Href::Relative(relative) => {
                let path = value.split(['?', '#']).next().unwrap_or_default();
                ensure!(
                    !value.contains('\\') &&
                        !path.split('/').any(|segment| segment == ".."),
                    "{kind} URL {value} must be relative to the website root, \
                     without a backslash or parent segment"
                );
                // Resolution also catches percent-encoded parent segments.
                ensure!(
                    relative.published_file("index.html")?.is_some(),
                    "{kind} URL {value} resolves outside the website root"
                );
                Placement::Root
            },
        };
        Ok(Self { target: value.into(), placement })
    }

    /// The `href` from a page whose path to the website root is `prefix`.
    pub fn href(&self, prefix: &str) -> String {
        match self.placement {
            Placement::Root if prefix.is_empty() && self.target.is_empty() => {
                "./".into()
            },
            Placement::Root => format!("{prefix}{}", self.target),
            Placement::Absolute | Placement::Fragment => self.target.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HEADER_SCHEMES, NAVIGATION_SCHEMES, SiteBases, SiteLink};

    #[test]
    fn links_beneath_the_website_location_render_relative() {
        let bases =
            SiteBases::try_new(&["https://example.org/project/"]).unwrap();
        for (value, href) in [
            (
                "https://example.org/project/versions/",
                "../versions/",
            ),
            (
                "https://example.org/project/spec/#shape",
                "../spec/#shape",
            ),
            ("https://example.org/project/", "../"),
            (
                "https://example.org/about/",
                "https://example.org/about/",
            ),
        ] {
            let link = SiteLink::authored(
                value,
                NAVIGATION_SCHEMES,
                "navigation",
                &bases,
            )
            .unwrap_or_else(|error| panic!("{value}: {error:#}"));
            assert_eq!(link.href("../"), href, "{value}");
        }
    }

    #[test]
    fn relative_targets_render_behind_the_page_root_prefix() {
        for (value, href) in [
            ("spec/main/", "../../spec/main/"),
            ("pdf/document.pdf", "../../pdf/document.pdf"),
            (
                "./spec/?view=all#top",
                "../.././spec/?view=all#top",
            ),
            ("#contact", "#contact"),
            ("https://example.org/a/", "https://example.org/a/"),
            (
                "mailto:team@example.org",
                "mailto:team@example.org",
            ),
        ] {
            let link = SiteLink::authored(
                value,
                NAVIGATION_SCHEMES,
                "navigation",
                &SiteBases::default(),
            )
            .unwrap_or_else(|error| panic!("{value}: {error:#}"));
            assert_eq!(link.href("../../"), href, "{value}");
        }
        assert_eq!(
            SiteLink::page("guide/".into()).href("../"),
            "../guide/"
        );
    }

    #[test]
    fn host_relative_escaping_and_unsafe_targets_fail() {
        for value in [
            "",
            "/spec/",
            "//cdn.example.org/",
            "\\\\cdn.example.org/",
            "spec\\main/",
            "../outside/",
            "spec/../../outside/",
            "%2e%2e/outside/",
            "spec/%2E%2E/%2e%2e/outside/",
            "javascript:alert(1)",
            "data:text/html,x",
            "http://[::1/",
            "spec/\nmain/",
        ] {
            assert!(
                SiteLink::authored(
                    value,
                    NAVIGATION_SCHEMES,
                    "navigation",
                    &SiteBases::default(),
                )
                .is_err(),
                "accepted {value:?}"
            );
        }
        assert!(
            SiteLink::authored(
                "mailto:team@example.org",
                HEADER_SCHEMES,
                "header link",
                &SiteBases::default(),
            )
            .is_err()
        );
    }
}
