//! The configurable number of sources one discovery may select.
use {
    crate::view::RevisionView,
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// Project property that raises or lowers the discovery budget.
pub(crate) const SETTING: &str = "maxDiscoveredSources";

/// The most sources one discovery selects; it reports the others. Paths are
/// retained sorted, so the budget bounds memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceBudget(usize);

impl SourceBudget {
    /// Large enough for real repositories, small enough to stay in one
    /// publication's entry budget.
    pub const DEFAULT: Self =
        Self(crate::family_limits::PUBLICATION_ENTRIES as usize / 4);

    pub fn try_new(value: u64) -> Result<Self> {
        ensure!(
            (1..=crate::family_limits::PUBLICATION_ENTRIES).contains(&value),
            "ga:{SETTING} must be between 1 and {}",
            crate::family_limits::PUBLICATION_ENTRIES
        );
        Ok(Self(value as usize))
    }

    /// The budget `project` declares, else the default.
    pub(crate) async fn read(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Self> {
        match view.optional(project, SETTING).await? {
            None => Ok(Self::DEFAULT),
            Some(Term::Literal(value)) => {
                Self::try_new(value.value().parse().map_err(|_| {
                    anyhow::anyhow!("ga:{SETTING} must be a positive integer")
                })?)
            },
            Some(_) => bail!("ga:{SETTING} must be an integer literal"),
        }
    }

    /// The number of sources.
    pub(crate) fn sources(self) -> usize { self.0 }

    /// More sources beneath `root` define the website than may be selected.
    pub(super) fn exceeded(self, root: &str) -> anyhow::Error {
        anyhow::anyhow!(
            "more than {} sources in {root} define the website, and none of \
             them can be left out; raise ga:{SETTING} on the project (or \
             --max-sources for grapharch build)",
            self.0
        )
    }
}

impl Default for SourceBudget {
    fn default() -> Self { Self::DEFAULT }
}
