//! `ga:markdownNotation`: which notations the pages of a project have.
use {
    anyhow::{Result, bail, ensure},
    grapharch_core::view::RevisionView,
    oxrdf::{NamedNode, Term},
    serde::Deserialize,
};

/// Which notations count.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MarkdownNotation {
    /// Those that ordinary text does not contain by accident.
    #[default]
    Standard,
    /// Those of GitHub.
    Github,
    /// Also those that ordinary text can contain, such as `++added++`.
    All,
}

impl MarkdownNotation {
    /// The property that states it.
    pub const PROPERTY: &str = "markdownNotation";

    const fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Github => "github",
            Self::All => "all",
        }
    }

    /// The part of a page's revision that changes with what this step does.
    pub(crate) fn revision(self) -> String {
        format!("markdown-notation-v1:{}", self.name())
    }

    /// Whether notations that GitHub does not have count.
    pub(super) const fn is_extended(self) -> bool {
        !matches!(self, Self::Github)
    }

    /// What `project` states, or the default.
    pub async fn of(view: &RevisionView, project: &NamedNode) -> Result<Self> {
        let mut rows = view.objects(project, Self::PROPERTY).await?;
        let Some(row) = rows.next().await? else {
            return Ok(Self::default());
        };
        let Term::Literal(value) = &row["value"] else {
            bail!("ga:markdownNotation must be text")
        };
        ensure!(
            rows.next().await?.is_none(),
            "a project states at most one ga:markdownNotation"
        );
        match value.value() {
            "standard" => Ok(Self::Standard),
            "github" => Ok(Self::Github),
            "all" => Ok(Self::All),
            other => {
                bail!(
                    "ga:markdownNotation is \"standard\", \"github\" or \
                     \"all\", not {other:?}"
                )
            },
        }
    }
}
