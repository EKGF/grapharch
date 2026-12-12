//! The `hide` list of Material for MkDocs frontmatter: generated page regions
//! one page omits. Regions GraphArch has no counterpart for are accepted and
//! have no effect, as Material ignores regions a page does not render.
use {
    crate::publication::core::namespace::term,
    oxrdf::NamedNode,
    serde::Deserialize,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(in crate::publication::collectors) enum HiddenRegion {
    /// The navigation sidebar.
    Navigation,
    /// The outline of the page's headings.
    Toc,
    /// Material's header title; GraphArch shows the site title.
    Title,
    /// Material's previous/next footer.
    Footer,
    /// Material's breadcrumbs.
    Path,
    /// Material's tag list.
    Tags,
    /// Material's feedback widget.
    Feedback,
}

impl HiddenRegion {
    /// The `ga:PageRegion` this hides, when GraphArch renders one.
    pub(in crate::publication::collectors) fn term(self) -> Option<NamedNode> {
        match self {
            Self::Navigation => Some(term("NavigationRegion")),
            Self::Toc => Some(term("OutlineRegion")),
            Self::Path => Some(term("BreadcrumbRegion")),
            Self::Footer => Some(term("NeighborsRegion")),
            Self::Title | Self::Tags | Self::Feedback => None,
        }
    }
}

/// Material for MkDocs' page `icon`, kept when the icon bundle holds it.
pub(in crate::publication::collectors) struct HeroIcon;

impl HeroIcon {
    /// The bundled shortcode of `value`, such as `material-eye` for
    /// `material/eye`; an icon outside the bundle is reported and dropped.
    pub(in crate::publication::collectors) fn parse(
        value: Option<&str>,
    ) -> anyhow::Result<Option<oxrdf::Literal>> {
        let Some(value) = value else { return Ok(None) };
        let shortcode = value.trim().replace('/', "-");
        let found =
            crate::publication::core::icon::IconShortcode::try_new(&shortcode)
                .ok()
                .map(|shortcode| {
                    crate::publication::core::icon::Icon::from_source(
                        shortcode,
                        Default::default(),
                    )
                })
                .transpose()?
                .flatten();
        if found.is_none() {
            tracing::warn!(
                code = "page-icon-unknown",
                "page icon {value} is not in the bundled icon sets"
            );
            return Ok(None);
        }
        Ok(Some(oxrdf::Literal::new_simple_literal(
            shortcode,
        )))
    }
}
