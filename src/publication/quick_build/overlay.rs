//! A `ga:SiteOverlay`: statements layered on the zero-configuration website.
//!
//! The overlay becomes the generated target's profile, so the generated
//! scope, title, repository facts, header, sidebar and footer stay. Profile
//! statements it makes refine them: `ga:theme` (whose lineage must reach
//! `ga:RepositoryTheme`, the generated layout), `ga:siteRegistry`,
//! `ga:disableRenderer`, `ga:footerGroup` and `ga:navigation`, which replaces
//! only the region it declares. `ga:excludeSourcePath` and
//! `ga:excludeSourcePattern` narrow discovery.
use {
    super::configuration::ConfigurationFile,
    crate::publication::{
        document::class_diagram::ClassDiagrams,
        theme::{Builtin, Lineage},
        view::RevisionView,
        website::exclusions::SourceExclusions,
    },
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

/// A validated overlay and the decisions discovery and documentation take
/// from it before the website is collected.
pub(super) struct SiteOverlay {
    node:           NamedNode,
    file:           PathBuf,
    exclusions:     SourceExclusions,
    class_diagrams: ClassDiagrams,
}

impl SiteOverlay {
    pub(super) async fn read(
        view: &RevisionView,
        node: &NamedNode,
        file: &ConfigurationFile,
        root: &Path,
    ) -> Result<Self> {
        if view.optional(node, "theme").await?.is_some() {
            let lineage =
                Lineage::read(view, node, Builtin::Repository).await?;
            ensure!(
                lineage.builtin().repository_layout(),
                "the theme {} of overlay {node} refines {}, whose layout \
                 replaces the generated header, sidebar and footer; an \
                 overlay theme sets ga:baseTheme ga:RepositoryTheme (or \
                 another theme with the repository layout, such as \
                 ga:ReaderTheme) to keep them",
                lineage.selected(),
                lineage.builtin().iri()
            );
        }
        Ok(Self {
            node:           node.clone(),
            file:           file.path().to_owned(),
            exclusions:     SourceExclusions::read(root, view, node).await?,
            class_diagrams: ClassDiagrams::for_profile(view, node).await?,
        })
    }

    /// The resource that serves as the generated target's profile.
    pub(super) fn profile(&self) -> &NamedNode { &self.node }

    /// The overlay's own file, collected into the website's graph.
    pub(super) fn file(&self) -> &Path { &self.file }

    pub(super) fn exclusions(&self) -> SourceExclusions {
        self.exclusions.clone()
    }

    pub(super) fn class_diagrams(&self) -> ClassDiagrams {
        self.class_diagrams.clone()
    }
}
