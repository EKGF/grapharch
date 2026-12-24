//! The former addresses a page declares in its frontmatter. One that cannot
//! be a route costs only that redirect, never the page.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        diagnostics::{Diagnostic, Severity},
        page,
        quality_result::QualityResult,
    },
    oxrdf::{NamedNode, Quad},
};

/// The usable former routes of one page, and why others were left out.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct RouteAliases {
    pub(crate) routes: Vec<String>,
    refusals:          Vec<String>,
}

impl RouteAliases {
    /// Longest former address.
    const BYTES: usize = 2048;
    /// Most former addresses of one page.
    const MOST: usize = 64;

    pub(crate) fn declared(aliases: &[String]) -> Self {
        let mut declared = Self::default();
        for alias in aliases.iter().take(Self::MOST) {
            match Self::route(alias) {
                Ok(route) => declared.routes.push(route),
                Err(error) => {
                    declared.refusals.push(format!(
                        "This former address of the page does not redirect to \
                         it: {error:#}"
                    ));
                },
            }
        }
        if aliases.len() > Self::MOST {
            declared.refusals.push(format!(
                "Only the first {} of the page's {} former addresses redirect \
                 to it",
                Self::MOST,
                aliases.len()
            ));
        }
        declared
    }

    fn route(alias: &str) -> Result<String> {
        ensure!(
            alias.len() <= Self::BYTES,
            "it is longer than {} bytes",
            Self::BYTES
        );
        page::route("index.md", Some(alias))
    }

    /// The quality issues of the page `about`.
    pub(crate) fn issues(&self, about: &NamedNode) -> Result<Vec<Quad>> {
        let mut quads = Vec::new();
        for message in &self.refusals {
            let id =
                grapharch_core::dataset::identity("route-alias-diagnostic", &[
                    about.as_str(),
                    message,
                ]);
            let issue = Diagnostic::new(
                Severity::Error,
                "route-alias-invalid",
                message,
                about.as_str(),
            );
            quads.extend(QualityResult::contributed(about, id, &issue)?);
        }
        Ok(quads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsafe_alias_costs_only_itself() {
        let aliases = RouteAliases::declared(&[
            "../escape/".into(),
            "legacy/".into(),
            "https://example.org/".into(),
            "x".repeat(RouteAliases::BYTES + 1),
        ]);
        assert_eq!(aliases.routes, ["legacy/"]);
        assert_eq!(aliases.refusals.len(), 3);
    }

    #[test]
    fn aliases_beyond_the_limit_are_reported() {
        let declared: Vec<_> = (0..=RouteAliases::MOST)
            .map(|n| format!("old-{n}/"))
            .collect();
        let aliases = RouteAliases::declared(&declared);
        assert_eq!(aliases.routes.len(), RouteAliases::MOST);
        assert_eq!(aliases.refusals.len(), 1);
    }
}
