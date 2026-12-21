//! The generated regions one page hides, such as its sidebar or outline, and
//! the page frame it selects.
use {
    anyhow::{Result, bail},
    grapharch_core::namespace::term,
    grapharch_render_engine::model::Plan,
    oxrdf::{NamedNode, Term},
};

/// What `page` is called in a breadcrumb trail, when not by its title.
pub(super) async fn breadcrumb_label(
    plan: &Plan,
    page: &NamedNode,
) -> Result<Option<String>> {
    match plan.source.optional(page, "breadcrumbLabel").await? {
        Some(Term::Literal(label)) => Ok(Some(label.value().to_owned())),
        Some(other) => bail!("{page} has an invalid breadcrumb label {other}"),
        None => Ok(None),
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct PageRegions {
    navigation: bool,
    outline:    bool,
    breadcrumb: bool,
    dates:      bool,
    neighbors:  bool,
    marketing:  bool,
}

impl PageRegions {
    pub(super) async fn read(plan: &Plan, page: &NamedNode) -> Result<Self> {
        let mut regions = Self::default();
        let mut rows = plan.source.objects(page, "hiddenRegion").await?;
        while let Some(row) = rows.next().await? {
            let Term::NamedNode(region) = &row["value"] else {
                bail!("{page} hides a page region that is not a resource")
            };
            let flag = [
                ("NavigationRegion", &mut regions.navigation),
                ("OutlineRegion", &mut regions.outline),
                ("BreadcrumbRegion", &mut regions.breadcrumb),
                ("PageDatesRegion", &mut regions.dates),
                ("NeighborsRegion", &mut regions.neighbors),
            ]
            .into_iter()
            .find(|(name, _)| *region == term(name));
            match flag {
                Some((_, flag)) => *flag = true,
                None => bail!("{page} hides unknown page region {region}"),
            }
        }
        if let Some(frame) = plan.source.optional(page, "pageFrame").await? {
            match &frame {
                Term::NamedNode(frame) if *frame == term("MarketingFrame") => {
                    regions.marketing = true;
                },
                other => bail!("{page} selects unknown page frame {other}"),
            }
        }
        Ok(regions)
    }

    /// Whether the page hides its navigation sidebar.
    pub(super) fn navigation(self) -> bool { self.navigation }

    /// Whether the page hides its outline of headings.
    pub(super) fn outline(self) -> bool { self.outline }

    /// Whether the page hides its breadcrumb trail.
    pub(super) fn breadcrumb(self) -> bool { self.breadcrumb }

    /// Whether the page hides its source dates: the marketing frame omits
    /// them.
    pub(super) fn dates(self) -> bool { self.dates || self.marketing }

    /// Whether the page hides its previous and next page links.
    pub(super) fn neighbors(self) -> bool { self.neighbors }

    /// The body attribute of the page's frame, if it selects one.
    pub(super) fn frame_attribute(self) -> &'static str {
        if self.marketing {
            " data-page-frame=\"marketing\""
        } else {
            ""
        }
    }
}
