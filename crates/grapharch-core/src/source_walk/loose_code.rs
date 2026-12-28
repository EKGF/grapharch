//! Which source files that no package holds have a page.
use {
    super::inclusions::SourceInclusions,
    crate::view::RevisionView,
    anyhow::Result,
    oxrdf::NamedNode,
    std::{path::Path, sync::Arc},
};

/// Directories of files that serve the repository, not its readers.
const DIRECTORIES: [&str; 2] = ["scripts", "tests"];

/// The rule for source files that no package holds: scripts and tests have
/// no page, unless `ga:includeSourcePattern` matches them.
#[derive(Clone, Debug, Default)]
pub struct LooseCode(Arc<SourceInclusions>);

impl LooseCode {
    /// The rule with the inclusions of `project`.
    pub async fn read(
        view: &RevisionView,
        project: &NamedNode,
    ) -> Result<Self> {
        Ok(Self(Arc::new(
            SourceInclusions::read(view, project).await?,
        )))
    }

    /// Whether the file at `relative`, a path beneath the source directory,
    /// has a page.
    pub fn shows(&self, relative: &Path) -> bool {
        let parts: Vec<_> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect(); // bounded: the components of one path.
        let Some((name, directories)) = parts.split_last() else {
            return false;
        };
        let serves = directories
            .iter()
            .any(|directory| DIRECTORIES.contains(&directory.as_ref())) ||
            (name.starts_with("test_") &&
                relative
                    .extension()
                    .is_some_and(|extension| extension == "py"));
        !serves || self.0.include(&parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_and_tests_have_no_page_unless_included() -> Result<()> {
        let rule = LooseCode::default();
        for (path, shown) in [
            ("dredge.py", true),
            ("tools/dredge.rs", true),
            ("testing.py", true),
            ("scripts.py", true),
            ("scripts/dredge.py", false),
            ("harbour/scripts/dredge.rs", false),
            ("tests/dredge.py", false),
            ("harbour/test_dredge.py", false),
            ("test_dredge.rs", true),
        ] {
            assert_eq!(rule.shows(Path::new(path)), shown, "{path}");
        }
        let rule = LooseCode(Arc::new(SourceInclusions::of(&[
            "scripts/**",
            "**/test_dredge.py",
        ])?));
        for (path, shown) in [
            ("scripts/dredge.py", true),
            ("harbour/scripts/dredge.rs", false),
            ("harbour/test_dredge.py", true),
        ] {
            assert_eq!(rule.shows(Path::new(path)), shown, "{path}");
        }
        Ok(())
    }
}
