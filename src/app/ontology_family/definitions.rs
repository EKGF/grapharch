//! The publication definitions file of a family build. Its directory anchors
//! the `ga:sourcePath` of the project's image collector uses, whether the file
//! was named explicitly or discovered from repository publication hints.
use {
    super::site::SiteSource,
    anyhow::{Context, Result, bail},
    grapharch_collector_scanner::git::RepositoryScan,
    std::path::{Path, PathBuf},
};

/// Where the family's definitions file lives.
pub(super) enum FamilyDefinitions {
    /// An explicitly selected local file, collected on its own.
    File(PathBuf),
    /// The source-relative hints file declaring the project, collected with
    /// the rest of the source.
    Discovered(PathBuf),
}

/// The directory that configured image source paths are relative to.
pub(super) enum ImageRoot<'a> {
    /// A local directory: a definitions file's or a working tree's.
    Directory(PathBuf),
    /// A directory within a pinned repository commit.
    Pinned { scan: &'a RepositoryScan, directory: PathBuf },
}

impl FamilyDefinitions {
    /// The explicitly selected local file, if any.
    pub(super) fn file(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Discovered(_) => None,
        }
    }

    /// Resolve the image root against the source the family was read from.
    pub(super) fn image_root<'a>(
        &self,
        site: Option<&'a SiteSource>,
    ) -> Result<ImageRoot<'a>> {
        Ok(match self {
            Self::File(path) => ImageRoot::Directory(Self::parent(path)?),
            Self::Discovered(path) => {
                let directory = Self::parent(path)?;
                match site {
                    Some(SiteSource::Directory(root)) => {
                        ImageRoot::Directory(root.join(directory))
                    },
                    Some(SiteSource::Repository(scan)) => {
                        ImageRoot::Pinned { scan, directory }
                    },
                    None => {
                        bail!(
                            "discovered definitions {} need a directory or \
                             Git source",
                            path.display()
                        )
                    },
                }
            },
        })
    }

    fn parent(path: &Path) -> Result<PathBuf> {
        path.parent().map(Path::to_owned).with_context(|| {
            format!(
                "definitions file {} has no directory",
                path.display()
            )
        })
    }
}
