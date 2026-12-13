//! The page regions an authored navigation tree can occupy.
use {
    anyhow::{Result, bail},
    oxrdf::NamedNode,
    std::fmt,
};

/// A `ga:navigationRegion` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::publication::renderers::engine::website) enum NavigationRegion {
    /// Header tabs.
    Primary,
    /// The navigation rail beside the content.
    Sidebar,
    /// Link columns of the page footer.
    Footer,
}

impl NavigationRegion {
    pub(super) fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "primary" => Self::Primary,
            "sidebar" => Self::Sidebar,
            "footer" => Self::Footer,
            other => bail!("unknown navigation region {other}"),
        })
    }

    /// The `ga:navigationRegion` literal, also the HTML class prefix.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Sidebar => "sidebar",
            Self::Footer => "footer",
        }
    }
}

impl fmt::Display for NavigationRegion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// An authored navigation whose region would render nothing.
#[derive(Debug)]
pub(in crate::publication::renderers::engine::website) struct EmptyNavigationRegion
{
    pub(super) region:     NavigationRegion,
    pub(super) navigation: NamedNode,
}

impl fmt::Display for EmptyNavigationRegion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "navigation region \"{}\" ({}) has no entries; declare its \
             ga:navigationEntry resources or remove the ga:navigation",
            self.region, self.navigation
        )
    }
}

impl std::error::Error for EmptyNavigationRegion {}
