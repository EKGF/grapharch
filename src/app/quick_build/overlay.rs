//! The decisions that a build takes from the hints about its website before
//! the sources are collected: `ga:excludeSourcePath` and
//! `ga:excludeSourcePattern` narrow discovery, `ga:maxReferenceSubjects`
//! bounds the RDF reference, and `ga:edition` names the edition. A `ga:theme`
//! must reach `ga:RepositoryTheme`, the generated layout, or another
//! catalogue lineage.
use {
    crate::app::quick_build::pdf_grouping::PdfPolicy,
    anyhow::{Result, ensure},
    grapharch_class_diagram::ClassDiagrams,
    grapharch_collectors_markdown::MarkdownNotation,
    grapharch_core::{
        disabled_renderers::DisabledRenderers,
        publication_url::PublicationUrl,
        source_discovery::exclusions::SourceExclusions,
        theme::{Builtin, Lineage},
        view::RevisionView,
        website_address::WebsiteAddress,
    },
    grapharch_documentor_support::prefix_limit::PrefixLimit,
    oxrdf::NamedNode,
    std::path::Path,
};

/// Validated hints and the decisions discovery and documentation take
/// from it before the website is collected.
pub(super) struct SiteOverlay {
    exclusions:     SourceExclusions,
    class_diagrams: ClassDiagrams,
    disabled:       DisabledRenderers,
    pdf:            PdfPolicy,
    /// The `ga:maxReferenceSubjects` bound, when the overlay sets one.
    subjects:       grapharch_documentors_rdf::SubjectBound,
    /// The `ga:maxSourcePrefixes` limit, when the overlay sets one.
    prefixes:       Option<PrefixLimit>,
    /// The overlay's `ga:edition`, instead of the one that is found.
    edition:        super::edition::StatedEdition,
    /// The overlay's `dct:title`, replacing the discovered site title.
    title:          Option<String>,
    /// The address of the website the overlay states.
    address:        Option<PublicationUrl>,
    brand:          BrandDiscovery,
    /// The notations of its Markdown pages.
    notation:       MarkdownNotation,
    /// The publication definitions files the overlay selects
    /// (`ga:definitions`), relative to the source root.
    // bounded: the overlay's declared paths.
    definitions: Vec<String>,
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
                    "the website's dct:title must be a nonempty literal"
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
                    "the website's ga:definitions must be a source-relative \
                     path literal"
                )
            };
            ensure!(
                definitions.len() < 16,
                "the website's selects more than 16 definitions files"
            );
            definitions.push(path.value().to_owned());
        }
        definitions.sort();
        super::definitions::RetiredVersions::refuse(view, node).await?;
        Ok(Self {
            title,
            address: WebsiteAddress::stated_by(view, node).await?,
            brand,
            definitions,
            exclusions: SourceExclusions::read(root, view, node).await?,
            class_diagrams: ClassDiagrams::for_profile(view, node).await?,
            disabled: DisabledRenderers::read(view, node).await?,
            pdf: PdfPolicy::read(view, node).await?,
            subjects: grapharch_documentors_rdf::SubjectBound::read(view, node)
                .await?,
            prefixes: PrefixLimit::read(view, node).await?,
            notation: MarkdownNotation::of(view, node).await?,
            edition: super::edition::StatedEdition::read(view, node).await?,
        })
    }

    pub(super) fn exclusions(&self) -> SourceExclusions {
        self.exclusions.clone()
    }

    pub(super) fn address(&self) -> Option<&PublicationUrl> {
        self.address.as_ref()
    }

    pub(super) fn title(&self) -> Option<&str> { self.title.as_deref() }

    /// The definitions files the overlay selects, relative to the source.
    pub(super) fn definitions(&self) -> &[String] { &self.definitions }

    pub(super) fn brand(&self) -> BrandDiscovery { self.brand }

    /// The notations of the Markdown pages.
    pub(super) fn notation(&self) -> MarkdownNotation { self.notation }

    /// The renderers the overlay turns off, for the generated website and
    /// every specification it generates.
    pub(super) fn disabled(&self) -> DisabledRenderers { self.disabled }

    /// How the site groups its ontology PDFs.
    pub(super) fn pdf(&self) -> PdfPolicy { self.pdf }

    pub(super) fn subjects(&self) -> grapharch_documentors_rdf::SubjectBound {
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
