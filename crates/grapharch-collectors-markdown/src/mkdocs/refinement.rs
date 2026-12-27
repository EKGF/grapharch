//! What a build needs of an MkDocs configuration to refine its import.
use {
    super::{MkDocs, config::Config},
    crate::import_refinement::ImportRefinement,
    anyhow::{Result, ensure},
    grapharch_core::dataset::identity,
    oxrdf::NamedNode,
    std::path::Path,
    tokio::io::AsyncReadExt,
};

impl MkDocs {
    /// Leave out what hints about the website replace.
    pub fn refined_by(mut self, refinement: ImportRefinement) -> Self {
        self.refinement = refinement;
        self
    }

    /// The theme that an import gives the website, when it gives one.
    pub fn theme(project: &NamedNode) -> NamedNode {
        identity("mkdocs-theme", &[project.as_str()])
    }

    /// The directory of the pages that the configuration at `path` names,
    /// relative to it.
    pub async fn content(path: &Path) -> Result<String> {
        Ok(Config::parse(&Self::read(path).await?)?.docs)
    }

    pub(super) async fn read(path: &Path) -> Result<String> {
        ensure!(
            async_fs_io::metadata(path).await?.len() <= 128 * 1024,
            "MkDocs configuration exceeds 128 KiB"
        );
        let mut body = String::new(); // bounded: read at most128KiB plus one byte to detect overflow.
        async_fs_io::AsyncFile::open(path)
            .await?
            .take(128 * 1024 + 1)
            .read_to_string(&mut body)
            .await?;
        Ok(body)
    }
}
