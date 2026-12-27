//! The publication definitions file of a family build, and the directory that
//! the `ga:sourcePath` of the project's image collector uses starts from.
use {
    super::site::SiteSource,
    anyhow::{Context, Result, bail},
    grapharch_collectors_git::git::RepositoryScan,
    grapharch_core::dataset::identity,
    oxrdf::NamedNode,
    std::path::{Component, Path, PathBuf},
};

/// Where the family's definitions file lives.
pub(super) enum FamilyDefinitions {
    /// An explicitly selected local file, collected on its own.
    File(PathBuf),
    /// The source-relative hints file declaring the project, collected with
    /// the rest of the source.
    Discovered(PathBuf),
}

/// Where the images that definitions name are found.
pub(super) struct ImageRoot<'a> {
    pub(super) base: ImageBase<'a>,
    /// The directory of the definitions, when it is below the source root.
    definitions:     Option<PathBuf>,
}

/// The directory that configured image source paths are relative to.
pub(super) enum ImageBase<'a> {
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

    /// The source-relative path of definitions among the family's sources.
    pub(super) fn discovered(&self) -> Option<&Path> {
        match self {
            Self::File(_) => None,
            Self::Discovered(path) => Some(path),
        }
    }

    /// The collector of the definitions.
    pub(super) fn processor(&self, project: &str) -> NamedNode {
        match self {
            Self::File(_) => {
                NamedNode::new_unchecked("urn:grapharch:family-definitions")
            },
            Self::Discovered(path) => {
                identity("family-source", &[
                    project,
                    &path.to_string_lossy().replace('\\', "/"),
                ])
            },
        }
    }

    /// Resolve the image root against the source the family was read from:
    /// the root of the source, wherever in it the definitions are. Definitions
    /// kept outside the source have their images beside them.
    pub(super) fn image_root<'a>(
        &self,
        site: Option<&'a SiteSource>,
    ) -> Result<ImageRoot<'a>> {
        let within = match (self, site) {
            (Self::Discovered(path), _) => Some(path.as_path()),
            (Self::File(path), Some(SiteSource::Directory(root))) => {
                path.strip_prefix(root).ok()
            },
            (Self::File(_), _) => None,
        };
        let definitions = within
            .and_then(Path::parent)
            .filter(|directory| !directory.as_os_str().is_empty())
            .map(Path::to_owned);
        let base = match (self, site) {
            (Self::Discovered(_), Some(SiteSource::Repository(scan))) => {
                ImageBase::Pinned(scan)
            },
            (Self::Discovered(_), Some(SiteSource::Directory(root))) => {
                ImageBase::Directory(root.clone())
            },
            (Self::File(path), Some(SiteSource::Directory(root)))
                if path.starts_with(root) =>
            {
                ImageBase::Directory(root.clone())
            },
            (Self::File(path), _) => {
                ImageBase::Directory(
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
        };
        Ok(ImageRoot { base, definitions })
    }
}

impl ImageRoot<'_> {
    /// The path from the source root of the image that `source` names from
    /// the directory of the definitions, when it is there.
    pub(super) async fn beside(&self, source: &str) -> Result<Option<String>> {
        let Some(directory) = &self.definitions else {
            return Ok(None);
        };
        let source = Path::new(source);
        if !source
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return Ok(None);
        }
        let path = directory.join(source);
        let found = match &self.base {
            ImageBase::Directory(root) => {
                async_fs_io::try_exists(root.join(&path)).await?
            },
            ImageBase::Pinned(scan) => scan.find_blob(&path).await?.is_some(),
        };
        Ok(found.then(|| path.to_string_lossy().replace('\\', "/")))
    }
}
