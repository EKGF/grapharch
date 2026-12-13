//! One UTF-8 downloadable asset, retained in the graph for offline rendering.
use {
    crate::publication::{
        collectors::support::source::FileInput,
        core::{Collector, namespace::term, writer::ContributionStream},
    },
    anyhow::Result,
    async_trait::async_trait,
    oxrdf::{Literal, NamedNode},
    std::path::PathBuf,
};

/// Collector for one text download, such as a vocabulary or license file.
pub struct TextAssetFile {
    input:              FileInput,
    root:               PathBuf,
    repository_license: bool,
}
impl TextAssetFile {
    /// Register a text download under its source-relative artifact path.
    pub fn new(
        project: &str,
        collector: &str,
        root: PathBuf,
        path: PathBuf,
    ) -> Result<Self> {
        crate::publication::core::page::source_path(&root, &path)?;
        Ok(Self {
            input: FileInput::new(project, collector, path)?,
            root,
            repository_license: false,
        })
    }

    pub(crate) fn with_source_identity(mut self, source: &str) -> Result<Self> {
        self.input = self.input.with_source_identity(source)?;
        Ok(self)
    }

    pub(crate) fn with_repository_license(mut self) -> Self {
        self.repository_license = true;
        self
    }

    /// Stable resource identifying this asset and its fragment.
    pub fn fragment_id(&self) -> NamedNode { self.input.fragment_id() }
}
#[async_trait]
impl Collector for TextAssetFile {
    fn identity(&self) -> Result<crate::publication::core::SourceIdentity<'_>> {
        self.input.identity()
    }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (body, revision) = self.input.authored().await?;
        let path = crate::publication::core::page::source_path(
            &self.root,
            &self.input.path,
        )?;
        let kind = if self.repository_license {
            "repository-license-asset-v1"
        } else {
            "text-asset-v1"
        };
        let revision = format!("{kind}:{path}:{revision}");
        let fragment = self.fragment_id();
        let mut quads = self.input.description(
            &body,
            "text/plain",
            Some(fragment.clone()),
            None,
            &revision,
        )?;
        quads.extend([
            self.input.quad(&fragment, "type", term("TextAsset")),
            self.input.quad(
                &fragment,
                "sourcePath",
                Literal::new_simple_literal(&path),
            ),
            self.input.quad(
                &fragment,
                "route",
                Literal::new_simple_literal(&path),
            ),
        ]);
        if self.repository_license {
            quads.extend([
                self.input
                    .quad(&fragment, "type", term("RepositoryLicense")),
                self.input.quad(
                    &self.input.project,
                    "repositoryResource",
                    fragment.clone(),
                ),
            ]);
        }
        stream.push(quads).await?;
        Ok(revision)
    }
}
