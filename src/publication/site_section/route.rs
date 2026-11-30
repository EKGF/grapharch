//! The website-relative route of a section landing page.
use anyhow::{Result, ensure};

/// Empty for the home page, otherwise relative path segments ending in `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionRoute(String);

impl SectionRoute {
    pub(crate) fn try_new(route: &str) -> Result<Self> {
        ensure!(
            route.is_empty() ||
                (route.ends_with('/') &&
                    !route.starts_with('/') &&
                    route[..route.len() - 1].split('/').all(|segment| {
                        !segment.is_empty() &&
                            segment != "." &&
                            segment != ".." &&
                            segment.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() ||
                                    matches!(byte, b'-' | b'_' | b'.')
                            })
                    })),
            "section route {route:?} must be empty or relative path segments \
             ending in /"
        );
        Ok(Self(route.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }

    /// The generated Markdown file of this route's page.
    pub(crate) fn index_path(&self) -> String { format!("{}index.md", self.0) }

    /// A relative link from this route's page to another website route.
    pub(crate) fn link_to(&self, route: &str) -> String {
        let depth = self.0.matches('/').count();
        format!("{}{route}index.md", "../".repeat(depth))
    }
}
