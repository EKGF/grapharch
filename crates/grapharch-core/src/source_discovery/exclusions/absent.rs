//! Exclusions that leave nothing out.
use {
    super::{SourceExclusion, SourceExclusions},
    anyhow::Result,
    ignore::{Match, gitignore::GitignoreBuilder},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    },
};

/// The path of an exclusion.
struct ExcludedPath<'a> {
    root: &'a Path,
    path: &'a Path,
}

impl ExcludedPath<'_> {
    /// Whether the ignore files of the repository, which can start above the
    /// root, leave the path out. Build output is there on one machine and
    /// not on another, so its exclusion is no mistake.
    fn is_ignored(&self) -> Result<bool> {
        let repository = self
            .root
            .ancestors()
            .find(|folder| folder.join(".git").exists())
            .unwrap_or(self.root);
        // The deepest ignore file decides, as it does for Git.
        for folder in self
            .path
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(repository))
        {
            let file = folder.join(".gitignore");
            if !file.is_file() {
                continue;
            }
            let mut rules = GitignoreBuilder::new(folder);
            if let Some(error) = rules.add(file) {
                return Err(error.into());
            }
            // Nothing says whether the absent path would be a folder.
            match rules.build()?.matched_path_or_any_parents(self.path, true) {
                Match::None => {},
                Match::Ignore(_) => return Ok(true),
                Match::Whitelist(_) => return Ok(false),
            }
        }
        Ok(false)
    }
}

impl SourceExclusions {
    /// The excluded paths, relative to the documentation root, where nothing
    /// is and where Git would not ignore anything. A pattern is a rule for
    /// later files too, so it can match nothing.
    // bounded: MAX_EXCLUSIONS.
    pub async fn absent(&self) -> Result<BTreeSet<PathBuf>> {
        let root = self.root.clone();
        // bounded: MAX_EXCLUSIONS.
        let paths: Vec<PathBuf> = self
            .entries
            .iter()
            .filter_map(|entry| {
                match entry {
                    SourceExclusion::Path(path) => Some(path.clone()),
                    SourceExclusion::Pattern(_) => None,
                }
            })
            .collect();
        tokio::task::spawn_blocking(move || {
            let mut absent = BTreeSet::new(); // bounded: `paths`.
            for path in &paths {
                let excluded = ExcludedPath { root: &root, path };
                if !path.try_exists()? && !excluded.is_ignored()? {
                    absent.insert(path.strip_prefix(&root)?.to_owned());
                }
            }
            Ok(absent)
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use {super::*, crate::source_discovery::exclusions::SourcePattern};

    #[tokio::test]
    async fn only_a_path_that_git_would_keep_is_absent() -> Result<()> {
        let repository = tempfile::tempdir()?;
        let root = repository.path().join("docs");
        for folder in [".git", "docs/diagrams", "docs/quay"] {
            std::fs::create_dir_all(repository.path().join(folder))?;
        }
        std::fs::write(
            repository.path().join(".gitignore"),
            "/docs/cache\nkept/\n",
        )?;
        std::fs::write(root.join("diagrams/.gitignore"), "out/\n")?;
        std::fs::write(root.join(".gitignore"), "!kept/\n")?;
        let mut entries: Vec<_> = [
            "quay",
            "pier",
            "diagrams/out",
            "diagrams/out/red.svg",
            "diagrams/outer",
            "cache",
            "kept",
        ]
        .iter()
        .map(|path| SourceExclusion::Path(root.join(path)))
        .collect();
        entries.push(SourceExclusion::Pattern(SourcePattern::parse(
            "**/none/",
        )?));
        let absent = SourceExclusions::new(&root, entries).absent().await?;
        let expected = ["diagrams/outer", "kept", "pier"].map(PathBuf::from);
        assert_eq!(absent, BTreeSet::from(expected));
        Ok(())
    }
}
