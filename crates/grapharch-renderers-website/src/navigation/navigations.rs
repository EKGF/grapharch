//! The navigation trees of one website, by region.
use {
    super::{
        super::catalog::Catalog,
        entry::optional_text,
        region::NavigationRegion,
        sections,
        tree::Tree,
    },
    anyhow::{Result, ensure},
    grapharch_render_engine::{
        markup::html_escape as esc,
        model::{Plan, node},
    },
    std::collections::BTreeMap,
};

pub(crate) struct Navigations {
    pub(super) trees:    BTreeMap<NavigationRegion, Tree>,
    pub(super) sections: Option<sections::Sections>,
    pub documentation:   bool,
}
impl Navigations {
    pub async fn read(plan: &Plan, catalog: &Catalog) -> Result<Self> {
        let layout = optional_text(plan, &plan.profile, "layout").await?;
        ensure!(
            layout.as_deref().is_none_or(|layout| {
                matches!(layout, "documentation" | "sectioned")
            }),
            "website layout must be documentation or sectioned"
        );
        let documentation = layout.is_some();
        let mut trees = BTreeMap::new(); // bounded: three named regions.
        let mut without_primary = false;
        let mut rows = plan.source.objects(&plan.profile, "navigation").await?;
        while let Some(row) = rows.next().await? {
            ensure!(
                trees.len() < 3,
                "at most three navigation regions are supported"
            );
            let id = node(&row["value"])?;
            let region = NavigationRegion::parse(
                &plan.source.text(id, "navigationRegion").await?,
            )?;
            ensure!(
                !trees.contains_key(&region),
                "duplicate navigation region {region}"
            );
            match Tree::read(plan, catalog, id, region).await? {
                Some(tree) => {
                    trees.insert(region, tree);
                },
                None => {
                    without_primary |= region == NavigationRegion::Primary;
                },
            }
        }
        // Without the page of any tab there are no sections to show.
        let sections =
            if layout.as_deref() == Some("sectioned") && !without_primary {
                ensure!(
                    !trees.contains_key(&NavigationRegion::Sidebar),
                    "sectioned layout derives its sidebar from page \
                     ownership; omit independent sidebar navigation. Each \
                     primary tab owns this website's pages, so a tab cannot \
                     lead to another website; for primary navigation that \
                     links sibling websites, use ga:layout \"documentation\" \
                     with explicit primary and sidebar trees"
                );
                Some(sections::Sections::read(
                    trees.get(&NavigationRegion::Primary).ok_or_else(|| {
                        anyhow::anyhow!(
                            "sectioned layout requires primary navigation"
                        )
                    })?,
                    catalog,
                )?)
            } else {
                None
            };
        Ok(Self { trees, sections, documentation })
    }

    pub fn sectioned(&self) -> bool { self.sections.is_some() }

    /// The sidebar of tabs mode: only the active top-level section's pages
    /// under its title, or none when the section has no pages beneath it.
    pub fn tab_sidebar(&self, active: &str, prefix: &str) -> Option<String> {
        let tree = self.trees.get(&NavigationRegion::Sidebar)?;
        let root = tree
            .children
            .get(&None)?
            .iter()
            .find(|id| tree.active(id, active))?;
        tree.children.get(&Some(root.clone()))?;
        let entry = &tree.entries[root];
        let label = esc(&entry.label);
        let href = entry
            .href
            .as_ref()
            .filter(|_| entry.page.as_deref() != Some(active))
            .map(|href| href.href(prefix));
        let title = super::super::sidebar_tree::SidebarItem {
            id:      root,
            href:    href.as_deref(),
            label:   &entry.label,
            current: false.into(),
            hint:    None,
            note:    None,
        }
        .anchor();
        Some(format!(
            "<nav class=\"sidebar-navigation tab-sidebar\" \
             aria-label=\"{label}\">{}{}</nav>",
            super::super::sidebar_tree::heading(&title),
            tree.html(Some(root), active, prefix),
        ))
    }

    pub fn html(
        &self,
        region: NavigationRegion,
        active: &str,
        prefix: &str,
    ) -> Option<String> {
        self.html_context(region, active, active, prefix)
    }

    pub fn html_context(
        &self,
        region: NavigationRegion,
        active: &str,
        owner: &str,
        prefix: &str,
    ) -> Option<String> {
        let tree = match (region, &self.sections) {
            (NavigationRegion::Sidebar, Some(sections)) => {
                sections.sidebar(owner)
            },
            _ => self.trees.get(&region),
        };
        tree.map(|tree| {
            if region == NavigationRegion::Footer {
                return format!(
                    "<div class=\"footer-navigation\">{}</div>",
                    tree.footer_columns(prefix)
                );
            }
            format!(
                "<nav class=\"{region}-navigation\" aria-label=\"{}\">{}</nav>",
                esc(&tree.title),
                if region == NavigationRegion::Primary {
                    tree.tabs(
                        active,
                        self.sections
                            .as_ref()
                            .map(|sections| sections.anchor(owner))
                            .unwrap_or(owner),
                        prefix,
                        "",
                    )
                } else {
                    tree.html(None, active, prefix)
                }
            )
        })
    }
}
