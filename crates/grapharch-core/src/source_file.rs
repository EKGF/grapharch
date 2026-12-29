//! The name of a collected file: its path relative to the repository that
//! holds it. The graph, and with it everything published, names a file this
//! way, so a publication neither tells where it was built nor depends on it.
use {
    anyhow::{Context, Result},
    std::{
        path::{Component, MAIN_SEPARATOR, Path, PathBuf},
        sync::Arc,
    },
};

/// The scheme of the IRIs that relative references in a source resolve
/// against. It names a file by its path in the repository.
const SCHEME: &str = "grapharch-source";

/// The directory that collected files are named relative to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRoot(Arc<Directories>);

/// One directory, as its canonical path and as a caller may spell it.
#[derive(Debug, PartialEq, Eq)]
struct Directories {
    canonical: PathBuf,
    /// Differs from `canonical` where a symbolic link leads to it.
    spelled:   PathBuf,
}

impl SourceRoot {
    /// The repository that holds the directory or file `place`, or its
    /// directory when no repository does.
    pub async fn enclosing(place: &Path) -> Result<Self> {
        let directory = if async_fs_io::metadata(place).await?.is_file() {
            place.parent().context("a file is in a directory")?
        } else {
            place
        };
        // The parent of a bare file name is the working directory.
        let directory = if directory.as_os_str().is_empty() {
            Path::new(".")
        } else {
            directory
        };
        let canonical = async_fs_io::canonicalize(directory).await?;
        for candidate in canonical.ancestors() {
            if async_fs_io::try_exists(candidate.join(".git")).await? {
                let spelled = Self::ancestor(directory, candidate, &canonical)
                    .unwrap_or_else(|| candidate.to_owned());
                return Ok(Self::of(candidate.to_owned(), spelled));
            }
        }
        Ok(Self::of(canonical, directory.to_owned()))
    }

    /// `directory` itself, such as the place a pinned tree is written to.
    pub fn at(directory: &Path) -> Self {
        Self::of(directory.to_owned(), directory.to_owned())
    }

    fn of(canonical: PathBuf, spelled: PathBuf) -> Self {
        Self(Arc::new(Directories { canonical, spelled }))
    }

    /// The file at `path` beneath this directory that was written from the
    /// ontology file in the program at `name` in the GraphArch repository,
    /// which is what a publication calls it.
    pub fn built_in(&self, name: &str, path: impl Into<PathBuf>) -> SourceFile {
        SourceFile {
            path:     path.into(),
            name:     SourceName(name.to_owned()),
            root:     Some(self.clone()),
            built_in: true,
        }
    }

    /// The part of `spelled` that names `root`, when the rest of it is the
    /// same as in the canonical path of the same directory.
    fn ancestor(
        spelled: &Path,
        root: &Path,
        canonical: &Path,
    ) -> Option<PathBuf> {
        let below = canonical.strip_prefix(root).ok()?;
        let mut ancestor = spelled.to_owned();
        for part in below.components().rev() {
            if ancestor.components().next_back() != Some(part) ||
                !ancestor.pop()
            {
                return None;
            }
        }
        Some(ancestor)
    }

    /// The canonical path of the directory.
    pub fn directory(&self) -> &Path { &self.0.canonical }

    /// The file at `path`, named relative to this directory. A file outside
    /// it is named by its file name alone.
    pub fn file(&self, path: impl Into<PathBuf>) -> SourceFile {
        let path = path.into();
        let relative = path
            .strip_prefix(&self.0.canonical)
            .or_else(|_| path.strip_prefix(&self.0.spelled))
            .ok();
        let name = SourceName::of(relative.unwrap_or(&path));
        SourceFile {
            path,
            name,
            root: Some(self.clone()),
            built_in: false,
        }
    }

    /// `text` with every path beneath this directory relative to it, and
    /// the directory itself as `.`.
    pub fn relative(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for directory in [&self.0.canonical, &self.0.spelled] {
            if !directory.is_absolute() || directory.parent().is_none() {
                continue;
            }
            let native = directory.display().to_string();
            // Messages may leave out the prefix of a Windows path.
            for form in [native.as_str(), native.trim_start_matches(r"\\?\")] {
                text = Self::without(&text, form);
            }
        }
        text
    }

    /// `text` with `directory` left out of the paths that start with it.
    fn without(text: &str, directory: &str) -> String {
        let mut kept = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(directory) {
            let (before, found) = rest.split_at(at);
            let after = &found[directory.len()..];
            kept.push_str(before);
            rest = after;
            // A `file:` IRI is another way to write the path.
            let iri = ["file://", "file:"]
                .into_iter()
                .find_map(|scheme| kept.strip_suffix(scheme))
                .map(str::len);
            let starts = iri.is_some() || !Self::is_within_path(&kept);
            if !starts || Self::continues_name(after) {
                kept.push_str(directory);
                continue;
            }
            if let Some(length) = iri {
                kept.truncate(length);
            }
            match after.strip_prefix([MAIN_SEPARATOR, '/']) {
                Some(below) => rest = below,
                // The full stop of a sentence then names the directory.
                None if after.starts_with('.') => {},
                None => kept.push('.'),
            }
        }
        kept.push_str(rest);
        kept
    }

    /// What follows `before` is in the middle of another path or address.
    fn is_within_path(before: &str) -> bool {
        before.chars().next_back().is_some_and(|last| {
            last.is_alphanumeric() || "-_.~%+/\\".contains(last)
        })
    }

    /// `after` continues the name of a directory, which only starts the same.
    fn continues_name(after: &str) -> bool {
        let mut following = after.chars();
        match following.next() {
            // The end of a sentence is not part of the name.
            Some('.') => {
                following.next().is_some_and(|next| !next.is_whitespace())
            },
            Some(next) => next.is_alphanumeric() || "-_".contains(next),
            None => false,
        }
    }
}

/// A path within a repository, separated by `/` on every platform.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceName(String);

impl SourceName {
    /// `path` when it stays within its directory, else its file name.
    fn of(path: &Path) -> Self {
        let mut parts = Vec::new(); // bounded: the components of one path.
        for component in path.components() {
            match component {
                Component::Normal(part) => parts.push(part.to_string_lossy()),
                Component::CurDir => {},
                Component::ParentDir |
                Component::RootDir |
                Component::Prefix(_) => {
                    return Self(
                        path.file_name().map_or_else(String::new, |name| {
                            name.to_string_lossy().into_owned()
                        }),
                    )
                },
            }
        }
        Self(parts.join("/"))
    }
}

/// One file to collect: where to read it, and what a publication calls it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    path:     PathBuf,
    name:     SourceName,
    root:     Option<SourceRoot>,
    /// Whether the file was written from one in the program.
    built_in: bool,
}

impl SourceFile {
    /// Whether the file was written from one of the ontology files in the
    /// program, which define GraphArch's terms.
    pub fn is_built_in(&self) -> bool { self.built_in }

    /// The existing file at `path`, named relative to the repository that
    /// holds it.
    pub async fn in_repository(path: &Path) -> Result<Self> {
        let path = async_fs_io::canonicalize(path).await?;
        Ok(SourceRoot::enclosing(&path).await?.file(path))
    }

    /// The directory that the name is relative to, if it is known.
    pub(crate) fn root(&self) -> Option<&SourceRoot> { self.root.as_ref() }

    /// Where the file is read. This path is never published.
    pub fn path(&self) -> &Path { &self.path }

    /// The path of the file in its repository.
    pub fn name(&self) -> &str { &self.name.0 }

    /// The file at `path`, which this file refers to.
    pub fn referring_to(&self, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        match &self.root {
            Some(root) => root.file(path),
            None => path.into(),
        }
    }

    /// The IRI that relative references in the file resolve against.
    pub fn base(&self) -> Result<url::Url> {
        let mut base = url::Url::parse(&format!("{SCHEME}:/"))?;
        base.path_segments_mut()
            .map_err(|()| anyhow::anyhow!("the source scheme has no path"))?
            .extend(self.name().split('/'));
        Ok(base)
    }

    /// `text` with every path beneath the root of the file relative to it.
    pub fn relative(&self, text: &str) -> String {
        match &self.root {
            Some(root) => root.relative(text),
            None => text.to_owned(),
        }
    }

    /// The path as UTF-8 text, which a collected file must have.
    pub fn checked(self) -> Result<Self> {
        self.path.to_str().with_context(|| {
            format!("source path is not UTF-8: {}", self.name())
        })?;
        Ok(self)
    }
}

/// A file whose repository is not known: a relative path is its own name,
/// any other file is named by its file name alone.
impl From<&str> for SourceFile {
    fn from(path: &str) -> Self { PathBuf::from(path).into() }
}

impl From<PathBuf> for SourceFile {
    fn from(path: PathBuf) -> Self {
        Self {
            name: SourceName::of(&path),
            path,
            root: None,
            built_in: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn files_are_named_relative_to_their_repository() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let repository = directory.path().join("a repository");
        let source = repository.join("docs");
        std::fs::create_dir_all(repository.join(".git"))?;
        std::fs::create_dir_all(&source)?;
        let root = SourceRoot::enclosing(&source).await?;
        assert_eq!(root.directory(), repository.canonicalize()?);
        for path in [&source, &source.canonicalize()?] {
            let file = root.file(path.join("a page.ttl"));
            assert_eq!(file.name(), "docs/a page.ttl");
            assert_eq!(
                file.base()?.as_str(),
                "grapharch-source:/docs/a%20page.ttl"
            );
            let told = root.relative(&format!(
                "read {} in {}",
                file.path().display(),
                repository.display()
            ));
            assert_eq!(
                told.replace(MAIN_SEPARATOR, "/"),
                "read docs/a page.ttl in ."
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_directory_without_a_repository_is_its_own_root() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = SourceRoot::enclosing(directory.path()).await?;
        assert_eq!(
            root.file(directory.path().join("ontology/harbour.ttl"))
                .name(),
            "ontology/harbour.ttl"
        );
        let beside = format!("{}-old", directory.path().display());
        assert_eq!(root.relative(&beside), beside);
        Ok(())
    }

    #[test]
    fn only_paths_beneath_the_directory_become_relative() {
        for (text, relative) in [
            ("read /work/a.ttl", "read a.ttl"),
            ("/work", "."),
            ("in /work.", "in ."),
            ("(/work/a.ttl)", "(a.ttl)"),
            ("path:/work/a.ttl", "path:a.ttl"),
            ("<file:///work/a.ttl>", "<a.ttl>"),
            ("/work/work/a.ttl", "work/a.ttl"),
            // Other text with the same letters stays as it is.
            (
                "https://example.org/work/a.ttl",
                "https://example.org/work/a.ttl",
            ),
            ("docs/work/a.ttl", "docs/work/a.ttl"),
            ("../work/a.ttl", "../work/a.ttl"),
            ("P/workbtP/0", "P/workbtP/0"),
            ("/workshop/a.ttl", "/workshop/a.ttl"),
            ("/work.old/a.ttl", "/work.old/a.ttl"),
        ] {
            assert_eq!(
                SourceRoot::without(text, "/work"),
                relative,
                "{text}"
            );
        }
    }

    #[test]
    fn a_file_elsewhere_is_named_without_its_directory() {
        let elsewhere = std::env::temp_dir().join("elsewhere");
        let root = SourceRoot::at(&elsewhere.join("harbour"));
        let file = elsewhere.join("definitions.ttl");
        assert_eq!(root.file(&file).name(), "definitions.ttl");
        assert_eq!(SourceFile::from(file).name(), "definitions.ttl");
        assert_eq!(
            SourceFile::from(PathBuf::from("./docs/page.md")).name(),
            "docs/page.md"
        );
    }

    #[test]
    fn relative_references_stay_within_the_repository() -> Result<()> {
        let base = SourceFile::from(PathBuf::from("data/berths.ttl")).base()?;
        for (reference, resolved) in [
            (
                "#Local",
                "grapharch-source:/data/berths.ttl#Local",
            ),
            ("berths.csv", "grapharch-source:/data/berths.csv"),
            ("../../../up.ttl", "grapharch-source:/up.ttl"),
        ] {
            assert_eq!(base.join(reference)?.as_str(), resolved);
        }
        Ok(())
    }
}
