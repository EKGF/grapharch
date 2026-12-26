//! A `ga:SiteOverlay`: statements layered on the zero-configuration website.
//!
//! The overlay becomes the generated target's profile, so the generated
//! scope, title, repository facts, header, sidebar and footer stay. Profile
//! statements it makes refine them: `ga:theme` (whose lineage must reach
//! `ga:RepositoryTheme`, the generated layout), `ga:siteRegistry`,
//! `ga:disableRenderer`, `ga:footerGroup`, `ga:filePermalink` and
//! `ga:navigation`, which replaces
//! only the region it declares. `ga:excludeSourcePath` and
//! `ga:excludeSourcePattern` narrow discovery; `ga:maxReferenceSubjects`
//! bounds the RDF reference, and `ga:edition` names the edition.
use {
    super::configuration::ConfigurationFile,
    crate::app::quick_build::pdf_grouping::PdfPolicy,
    anyhow::{Result, ensure},
    grapharch_class_diagram::ClassDiagrams,
    grapharch_core::{
        disabled_renderers::DisabledRenderers,
        source_discovery::exclusions::SourceExclusions,
        theme::{Builtin, Lineage},
        view::RevisionView,
    },
    grapharch_documentor_support::prefix_limit::PrefixLimit,
    oxrdf::NamedNode,
    std::path::{Path, PathBuf},
};

/// A validated overlay and the decisions discovery and documentation take
/// from it before the website is collected.
pub(super) struct SiteOverlay {
    /// The overlay declares a theme, navigation or footer.
    presents:       bool,
    node:           NamedNode,
    file:           PathBuf,
    exclusions:     SourceExclusions,
    class_diagrams: ClassDiagrams,
    disabled:       DisabledRenderers,
    pdf:            PdfPolicy,
    /// The `ga:maxReferenceSubjects` bound, when the overlay sets one.
    subjects:       super::subject_bound::SubjectBound,
    /// The `ga:maxSourcePrefixes` limit, when the overlay sets one.
    prefixes:       Option<PrefixLimit>,
    /// The overlay's `ga:edition`, instead of the one that is found.
    edition:        super::edition::StatedEdition,
    /// The overlay's `dct:title`, replacing the discovered site title.
    title:          Option<String>,
    brand:          BrandDiscovery,
    /// The publication definitions files the overlay selects
    /// (`ga:definitions`), relative to the source root.
    // bounded: the overlay's declared paths.
    definitions: Vec<String>,
    /// Explicitly configured specification versions.
    // bounded: the overlay's capped versions.
    versions: Vec<super::definitions::VersionDeclaration>,
}

/// Which conventional brand files a build may adopt for the overlay.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BrandDiscovery {
    /// The overlay declares no `ga:brandLogo` and allows discovery.
    pub(super) logo:    bool,
    /// The overlay declares no `ga:favicon` and allows discovery.
    pub(super) favicon: bool,
}

impl BrandDiscovery {
    /// Discovery for a build without an overlay.
    pub(super) fn all() -> Self { Self { logo: true, favicon: true } }
}

impl SiteOverlay {
    pub(super) async fn read(
        view: &RevisionView,
        node: &NamedNode,
        file: &ConfigurationFile,
        root: &Path,
    ) -> Result<Self> {
        if view.optional(node, "theme").await?.is_some() {
            // Any catalogue lineage is accepted: a theme without the
            // generated sidebar layout keeps its chrome, and the generated
            // sections take the standard sidebar body.
            Lineage::read(view, node, Builtin::Repository).await?;
        }
        let discover = match view.optional(node, "discoverBrandAssets").await? {
            None => true,
            Some(value) => {
                grapharch_core::theme::boolean("discoverBrandAssets", &value)?
            },
        };
        let title = match view
            .optional_by(
                node,
                &NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
            )
            .await?
        {
            None => None,
            Some(oxrdf::Term::Literal(title))
                if !title.value().trim().is_empty() =>
            {
                Some(title.value().to_owned())
            },
            Some(_) => {
                anyhow::bail!(
                    "overlay {node} dct:title must be a nonempty literal"
                )
            },
        };
        let brand = BrandDiscovery {
            logo:    discover &&
                view.optional(node, "brandLogo").await?.is_none(),
            favicon: discover &&
                view.optional(node, "favicon").await?.is_none(),
        };
        let mut definitions = Vec::new();
        let mut rows = view.objects(node, "definitions").await?;
        while let Some(row) = rows.next().await? {
            let oxrdf::Term::Literal(path) = &row["value"] else {
                anyhow::bail!(
                    "overlay {node} ga:definitions must be a source-relative \
                     path literal"
                )
            };
            ensure!(
                definitions.len() < 16,
                "overlay {node} selects more than 16 definitions files"
            );
            definitions.push(path.value().to_owned());
        }
        definitions.sort();
        let versions =
            super::definitions::VersionDeclaration::read_all(view, node)
                .await?;
        let mut presents = false;
        for field in ["theme", "navigation", "siteFooter", "footerGroup"] {
            presents |=
                view.objects(node, field).await?.next().await?.is_some();
        }
        Ok(Self {
            presents,
            versions,
            title,
            brand,
            definitions,
            node: node.clone(),
            file: file.path().to_owned(),
            exclusions: SourceExclusions::read(root, view, node).await?,
            class_diagrams: ClassDiagrams::for_profile(view, node).await?,
            disabled: DisabledRenderers::read(view, node).await?,
            pdf: PdfPolicy::read(view, node).await?,
            subjects: super::subject_bound::SubjectBound::read(view, node)
                .await?,
            prefixes: PrefixLimit::read(view, node).await?,
            edition: super::edition::StatedEdition::read(view, node).await?,
        })
    }

    /// The resource that serves as the generated target's profile.
    pub(super) fn profile(&self) -> &NamedNode { &self.node }

    /// The overlay's own file, collected into the website's graph.
    pub(super) fn file(&self) -> &Path { &self.file }

    pub(super) fn exclusions(&self) -> SourceExclusions {
        self.exclusions.clone()
    }

    pub(super) fn title(&self) -> Option<&str> { self.title.as_deref() }

    /// Whether the overlay declares presentation: a theme, navigation or
    /// footer.
    pub(super) fn presents(&self) -> bool { self.presents }

    /// The definitions files the overlay selects, relative to the source.
    pub(super) fn definitions(&self) -> &[String] { &self.definitions }

    /// The specification versions the overlay configures.
    pub(super) fn versions(&self) -> &[super::definitions::VersionDeclaration] {
        &self.versions
    }

    pub(super) fn brand(&self) -> BrandDiscovery { self.brand }

    /// The renderers the overlay turns off, for the generated website and
    /// every specification it generates.
    pub(super) fn disabled(&self) -> DisabledRenderers { self.disabled }

    /// How the site groups its ontology PDFs.
    pub(super) fn pdf(&self) -> PdfPolicy { self.pdf }

    pub(super) fn subjects(&self) -> super::subject_bound::SubjectBound {
        self.subjects
    }

    /// The limit on distinct source prefix bindings, when declared.
    pub(super) fn prefixes(&self) -> Option<PrefixLimit> { self.prefixes }

    pub(super) fn edition(&self) -> &super::edition::StatedEdition {
        &self.edition
    }

    pub(super) fn class_diagrams(&self) -> ClassDiagrams {
        self.class_diagrams.clone()
    }
}
