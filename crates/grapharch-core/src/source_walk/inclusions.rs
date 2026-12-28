//! The globs with which a project brings back what is left out by default.
use {
    super::walker::INCLUDE_SETTING,
    crate::{
        source_discovery::exclusions::{EntryKind, SourcePattern},
        view::RevisionView,
    },
    anyhow::{Result, bail, ensure},
    oxrdf::{NamedNode, Term},
};

/// Most inclusion patterns a project may declare.
const MAX_INCLUSIONS: usize = 64;

/// The `ga:includeSourcePattern` globs of a project.
#[derive(Clone, Debug, Default)]
pub(crate) struct SourceInclusions(Vec<SourcePattern>); // bounded: MAX_INCLUSIONS.

impl SourceInclusions {
    pub(crate) async fn read(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Self> {
        let mut patterns = Vec::new(); // bounded: MAX_INCLUSIONS.
        let mut rows = view.objects(project, INCLUDE_SETTING).await?;
        while let Some(row) = rows.next().await? {
            let Term::Literal(value) = &row["value"] else {
                bail!("ga:{INCLUDE_SETTING} must be a glob literal")
            };
            ensure!(
                patterns.len() < MAX_INCLUSIONS,
                "ga:{INCLUDE_SETTING} exceeds {MAX_INCLUSIONS} patterns"
            );
            patterns.push(SourcePattern::parse(value.value())?);
        }
        Ok(Self(patterns))
    }

    #[cfg(test)]
    pub(crate) fn of(patterns: &[&str]) -> Result<Self> {
        patterns
            .iter()
            .map(|value| SourcePattern::parse(value))
            .collect::<Result<_>>()
            .map(Self)
    }

    pub(crate) fn is_empty(&self) -> bool { self.0.is_empty() }

    /// Whether a glob matches the file at `relative`, with `/` separators.
    pub(crate) fn include(&self, relative: &str) -> bool {
        self.0
            .iter()
            .any(|pattern| pattern.matches(relative, EntryKind::File))
    }
}
