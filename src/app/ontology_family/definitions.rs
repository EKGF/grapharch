//! The publication definitions file of a family build, and the directory that
//! the `ga:sourcePath` of the project's image collector uses starts from.
use {
    super::site::SiteSource,
    anyhow::{Context, Result, bail},
    grapharch_collectors_git::git::RepositoryScan,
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
    /// A local directory: the source root, or the directory of definitions
    /// outside it.
    Directory(PathBuf),
    /// The root of a pinned repository commit.
    Pinned(&'a RepositoryScan),
}

impl FamilyDefinitions {
    /// The explicitly selected local file, if any.
    pub(super) fn file(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Discovered(_) => None,
        }
    }

    /// Resolve the image root against the source the family was read from:
    /// the root of the source, wherever in it the definitions are. Definitions
    /// kept outside the source have their images beside them.
    pub(super) fn image_root<'a>(
        &self,
        site: Option<&'a SiteSource>,
    ) -> Result<ImageRoot<'a>> {
        Ok(match (self, site) {
            (Self::Discovered(_), Some(SiteSource::Repository(scan))) => {
                ImageRoot::Pinned(scan)
            },
            (Self::Discovered(_), Some(SiteSource::Directory(root))) => {
                ImageRoot::Directory(root.clone())
            },
            (Self::File(path), Some(SiteSource::Directory(root)))
                if path.starts_with(root) =>
            {
                ImageRoot::Directory(root.clone())
            },
            (Self::File(path), _) => {
                ImageRoot::Directory(
                    path.parent()
                        .with_context(|| {
                            format!(
                                "definitions file {} has no directory",
                                path.display()
                            )
                        })?
                        .to_owned(),
                )
            },
            (Self::Discovered(path), None) => {
                bail!(
                    "discovered definitions {} need a directory or Git source",
                    path.display()
                )
            },
        })
    }
}
