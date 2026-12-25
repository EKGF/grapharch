use {
    super::*,
    std::{path::Path, process::Command},
};

struct Repository(tempfile::TempDir);

impl Repository {
    fn new() -> Result<Self> {
        let repository = Self(tempfile::tempdir()?);
        repository.git(0, &["init", "-q", "-b", "trunk"])?;
        Ok(repository)
    }

    fn root(&self) -> &Path { self.0.path() }

    fn git(&self, second: i64, arguments: &[&str]) -> Result<()> {
        let date = format!("@{second} +0000");
        let status = Command::new("git")
            .current_dir(self.root())
            .args([
                "-c",
                "user.name=Harbour Master",
                "-c",
                "user.email=harbour@example.org",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=none",
            ])
            .args(arguments)
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .status()?;
        ensure!(status.success(), "git {arguments:?}");
        Ok(())
    }

    /// Commit `body` as the content of `path`, or its removal, at `second`.
    fn commit(
        &self,
        second: i64,
        path: &str,
        body: Option<&str>,
    ) -> Result<()> {
        let file = self.root().join(path);
        match body {
            Some(body) => {
                std::fs::create_dir_all(file.parent().unwrap())?;
                std::fs::write(file, body)?;
            },
            None => std::fs::remove_file(file)?,
        }
        self.git(second, &["add", "-A"])?;
        self.git(second, &["commit", "-q", "-m", path])
    }

    /// The seconds at which `path` was created and last changed.
    fn dates(&self, paths: &[&str]) -> Result<Vec<Option<(i64, i64)>>> {
        let paths: Vec<String> =
            paths.iter().map(|path| (*path).to_owned()).collect();
        let found = history::changes(self.root(), &paths)?;
        Ok(paths
            .iter()
            .map(|path| {
                found.get(path).map(|revision| {
                    assert_eq!(revision.author, "Harbour Master");
                    (
                        revision.created.as_second(),
                        revision.date.as_second(),
                    )
                })
            })
            .collect())
    }
}

#[test]
fn each_source_has_its_oldest_and_newest_change() -> Result<()> {
    let harbour = Repository::new()?;
    harbour.commit(1000, "README.md", Some("harbour"))?;
    harbour.commit(2000, "docs/quay/berth.md", Some("one"))?;
    harbour.commit(3000, "docs/quay/crane.md", Some("one"))?;
    harbour.commit(4000, "docs/quay/berth.md", Some("two"))?;
    harbour.commit(5000, "docs/tides.md", Some("one"))?;
    assert_eq!(
        harbour.dates(&[
            "README.md",
            "docs/quay/berth.md",
            "docs/quay/crane.md",
            "docs/tides.md",
            "docs/quay",
            "docs/absent.md",
        ])?,
        [
            Some((1000, 1000)),
            Some((2000, 4000)),
            Some((3000, 3000)),
            Some((5000, 5000)),
            Some((2000, 4000)),
            None,
        ]
    );
    Ok(())
}

#[test]
fn a_file_that_replaced_a_directory_has_the_dates_of_both() -> Result<()> {
    let harbour = Repository::new()?;
    harbour.commit(1000, "quay/berth.md", Some("one"))?;
    harbour.commit(2000, "quay/berth.md", None)?;
    std::fs::remove_dir(harbour.root().join("quay"))?;
    harbour.commit(3000, "quay", Some("a file"))?;
    harbour.commit(4000, "README.md", Some("harbour"))?;
    assert_eq!(harbour.dates(&["quay", "quay/berth.md"])?, [
        Some((1000, 3000)),
        Some((1000, 1000)),
    ]);
    Ok(())
}
