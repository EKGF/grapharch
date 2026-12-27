//! The websites of examples and other projects inside the source directory.
//! A page of theirs with `permalink: /` is the home page of that website, not
//! of the one that is built. The addresses that its pages state count there
//! too; here they have those of their files.
use {
    anyhow::Result,
    grapharch_collectors_markdown::PageHead,
    grapharch_core::{
        page::{PageFormat, source_path},
        source_walk::GRAPHARCH_DIRECTORY,
    },
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
    },
};

/// The names of a folder whose folders are each an example.
const EXAMPLES: [&str; 2] = ["example", "examples"];

/// Tells which project inside the source directory a file belongs to.
pub(super) struct Subprojects<'a> {
    source: &'a Path,
    /// Whether a folder is that of a project.
    // bounded: the folders of the pages of the source budget.
    known: BTreeMap<PathBuf, bool>,
}

impl<'a> Subprojects<'a> {
    pub(super) fn of(source: &'a Path) -> Self {
        Self { source, known: BTreeMap::new() }
    }

    /// The folder of the innermost example or other project with `file`, or
    /// nothing for a file of the project that is built.
    pub(super) async fn folder(
        &mut self,
        file: &Path,
    ) -> Result<Option<PathBuf>> {
        for folder in file.ancestors().skip(1) {
            if folder == self.source || !folder.starts_with(self.source) {
                break;
            }
            let project = match self.known.get(folder) {
                Some(project) => *project,
                None => {
                    let project = self.is_project(folder).await?;
                    self.known.insert(folder.to_owned(), project);
                    project
                },
            };
            if project {
                return Ok(Some(folder.to_owned()));
            }
        }
        Ok(None)
    }

    /// Whether `folder` is an example, a repository or has settings of its
    /// own.
    async fn is_project(&self, folder: &Path) -> Result<bool> {
        let examples = |folder: &Path| {
            folder != self.source &&
                folder
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| EXAMPLES.contains(&name))
        };
        if examples(folder) || folder.parent().is_some_and(examples) {
            return Ok(true);
        }
        // A directory in a clone, a file in a submodule or a worktree.
        Ok(
            async_fs_io::try_exists(&folder.join(".git")).await? ||
                async_fs_io::try_exists(&folder.join(GRAPHARCH_DIRECTORY))
                    .await?,
        )
    }
}

/// The pages that ask to be a home page.
pub(super) struct HomeClaims<'a> {
    source:         &'a Path,
    /// Those of the website that is built, each with its name in the source
    /// directory.
    // bounded: the discovery source budget.
    pub(super) own: Vec<(PageFormat, String)>,
    /// The folders of the projects with a home page of their own.
    // bounded: as above.
    websites: BTreeSet<PathBuf>,
}

impl<'a> HomeClaims<'a> {
    pub(super) async fn read(
        source: &'a Path,
        files: &[PathBuf],
    ) -> Result<Self> {
        let mut projects = Subprojects::of(source);
        let mut claims =
            Self { source, own: Vec::new(), websites: BTreeSet::new() };
        for path in files {
            let Some(format) = PageFormat::of(path) else {
                continue
            };
            if !PageHead::read(path).await?.claims_root() {
                continue;
            }
            match projects.folder(path).await? {
                Some(folder) => {
                    claims.websites.insert(folder);
                },
                None => {
                    claims.own.push((format, source_path(source, path)?));
                },
            }
        }
        Ok(claims)
    }

    /// Whether the page at `path` is of the website of another project.
    pub(super) fn elsewhere(&self, path: &Path) -> bool {
        path.ancestors()
            .take_while(|folder| *folder != self.source)
            .any(|folder| self.websites.contains(folder))
    }
}
