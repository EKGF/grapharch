//! Bounded source-root images, retained through the shared binary-asset format.
use {
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_core::{
        Collector,
        Described,
        ImageAsset,
        SourceIdentity,
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        image_assets::MAX_IMAGE_BYTES,
        svg_css::LenientStyles,
        unresolved_image::UnresolvedImage,
        writer::ContributionStream,
    },
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
    tokio::io::AsyncReadExt,
};

/// Stable diagnostic code of an SVG style rule removed from an image.
pub(crate) const EXTERNAL_STYLE_DROPPED: &str = "svg-external-style-dropped";

/// One SVG, PNG, or JPEG image beneath an explicitly selected source root.
pub struct LocalImageFile {
    project:   String,
    processor: String,
    source:    String,
    root:      PathBuf,
    path:      PathBuf,
    id:        NamedNode,
}

impl LocalImageFile {
    /// Validate a source-owned image and identify it by its root-relative path.
    pub async fn new(project: &str, root: &Path, path: &Path) -> Result<Self> {
        NamedNode::new(project)?;
        let root = async_fs_io::canonicalize(root).await?;
        let path =
            async_fs_io::canonicalize(path).await.with_context(|| {
                format!("local Markdown image {}", path.display())
            })?;
        ensure!(
            path.starts_with(&root),
            "local Markdown image escapes documentation root"
        );
        ensure!(
            async_fs_io::metadata(&path).await?.is_file(),
            "local Markdown image must be a regular file"
        );
        Self::mime(&path)?;
        let source = grapharch_core::page::source_path(&root, &path)?;
        Ok(Self {
            project: project.into(),
            processor: identity("local-image-collector", &[project, &source])
                .into_string(),
            id: identity("local-image-asset", &[project, &source]),
            source,
            root,
            path,
        })
    }

    pub async fn reference(
        project: &str,
        root: Option<&Path>,
        source: &Path,
        destination: &str,
    ) -> Result<Self> {
        let (root, path) =
            Self::reference_path(root, source, destination).await?;
        Self::new(project, &root, &path).await
    }

    pub async fn reference_path(
        root: Option<&Path>,
        source: &Path,
        destination: &str,
    ) -> Result<(PathBuf, PathBuf)> {
        ensure!(
            !destination.starts_with("//") && !destination.contains('\\'),
            "local Markdown images must use source-relative or \
             site-root-relative paths"
        );
        ensure!(
            !destination.starts_with('/') || root.is_some(),
            "site-root-relative images require an explicit documentation root"
        );
        let source = async_fs_io::canonicalize(source).await?;
        let root = root.unwrap_or_else(|| {
            source.parent().expect("canonical file has a parent")
        });
        let base = url::Url::from_file_path(&source)
            .map_err(|()| anyhow::anyhow!("invalid Markdown source path"))?;
        let resolved = if let Some(relative) = destination.strip_prefix('/') {
            let root = async_fs_io::canonicalize(root).await?;
            url::Url::from_directory_path(root)
                .map_err(|()| anyhow::anyhow!("invalid documentation root"))?
                .join(relative)?
        } else {
            base.join(destination)?
        };
        ensure!(
            resolved.scheme() == "file" &&
                resolved.query().is_none() &&
                resolved.fragment().is_none(),
            "local Markdown images cannot have queries or fragments"
        );
        let path = resolved.to_file_path().map_err(|()| {
            anyhow::anyhow!("invalid local Markdown image path")
        })?;
        Ok((async_fs_io::canonicalize(root).await?, path))
    }

    /// Why [`Self::reference`] refuses `destination`, without the paths of
    /// the build machine that its error names.
    pub(crate) async fn refusal(
        root: Option<&Path>,
        source: &Path,
        destination: &str,
    ) -> UnresolvedImage {
        match Self::reference_path(root, source, destination).await {
            Ok((root, path)) => Self::refusal_of(&root, &path).await,
            Err(_) => UnresolvedImage::Outside,
        }
    }

    /// Why [`Self::new`] refuses the file at `path` beneath `root`.
    pub async fn refusal_of(root: &Path, path: &Path) -> UnresolvedImage {
        let Ok(path) = async_fs_io::canonicalize(path).await else {
            return UnresolvedImage::Missing;
        };
        match async_fs_io::canonicalize(root).await {
            Ok(root) if path.starts_with(&root) => UnresolvedImage::Unsupported,
            _ => UnresolvedImage::Outside,
        }
    }

    /// Retain the image as a configured collector use's declared asset.
    pub fn with_asset(
        mut self,
        processor: &NamedNode,
        asset: NamedNode,
    ) -> Result<Self> {
        self.processor = processor.as_str().to_owned();
        self.id = asset;
        Ok(self)
    }

    /// Stable project-scoped retained-image identity.
    pub fn id(&self) -> NamedNode { self.id.clone() }

    fn mime(path: &Path) -> Result<&'static str> {
        grapharch_core::source_format::image_mime(path)
    }

    pub fn supported(path: &Path) -> bool { Self::mime(path).is_ok() }
}

#[async_trait]
impl Collector for LocalImageFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> {
        Ok(SourceIdentity {
            project:   &self.project,
            processor: &self.processor,
            source:    &self.source,
            describes: Described::File(self.path.clone().into()),
        })
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let result = async {
            let path = async_fs_io::canonicalize(&self.path).await?;
            ensure!(
                path.starts_with(&self.root),
                "local Markdown image escapes documentation root"
            );
            let file = async_fs_io::AsyncFile::open(&path).await?;
            ensure!(
                file.metadata().await?.len() <= MAX_IMAGE_BYTES as u64,
                "image exceeds 8 MiB budget"
            );
            let mut bytes = Vec::new(); // bounded: image reader caps input at 8 MiB plus one overflow byte.
            file.take(MAX_IMAGE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .await?;
            let mime = Self::mime(&path)?;
            let asset = ImageAsset {
                project:   &self.project,
                processor: &self.processor,
                source:    &self.source,
                id:        &self.id,
            };
            let (bytes, dropped) = if mime == "image/svg+xml" {
                match LenientStyles::apply(&bytes) {
                    Ok(styles) => {
                        let dropped = styles.dropped();
                        (styles.into_bytes(), dropped)
                    },
                    // Malformed markup fails validation below.
                    Err(_) => (bytes, 0),
                }
            } else {
                (bytes, 0)
            };
            if dropped > 0 {
                asset
                    .observer()
                    .contribute(
                        stream,
                        &self.id,
                        Diagnostic::new(
                            Severity::Warning,
                            EXTERNAL_STYLE_DROPPED,
                            format!(
                                "Removed {dropped} SVG style rule(s) that \
                                 reference external resources; the image is \
                                 published without them"
                            ),
                            self.id.as_str(),
                        )
                        .at(SourceLocation::file(&self.source))
                        .suggest(
                            "Embed fonts and images as data: URLs, or remove \
                             the external style references",
                        ),
                    )
                    .await?;
            }
            asset.write_checked(&bytes, mime, stream).await
        }
        .await;
        result.with_context(|| format!("local image {}", self.source))
    }
}
