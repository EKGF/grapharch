//! Generated website regions a profile may explicitly omit or rearrange.
use {super::flag::Flag, anyhow::Result, grapharch_render_engine::model::Plan};

const SITE_SEARCH: Flag<'static> = Flag::new("siteSearch", true);
const SEARCH_HIGHLIGHT: Flag<'static> = Flag::new("searchHighlight", false);
const BREADCRUMBS: Flag<'static> = Flag::new("breadcrumbs", true);
const PAGE_NEIGHBORS: Flag<'static> = Flag::new("pageNeighbors", true);
const PRIMARY_NAVIGATION: Flag<'static> = Flag::new("primaryNavigation", true);
const OUTLINE_IN_SIDEBAR: Flag<'static> = Flag::new("outlineInSidebar", false);
const SIDEBAR_SECTIONS: Flag<'static> = Flag::new("sidebarSections", false);
const SIDEBAR_FOLLOWS_TAB: Flag<'static> =
    Flag::new("sidebarFollowsTab", false);
const LINKED_CONTENT_TABS: Flag<'static> = Flag::new("linkedContentTabs", true);
const FOOTER_DESCRIPTION: Flag<'static> = Flag::new("footerDescription", true);
const SMART_SYMBOLS: Flag<'static> = Flag::new("smartSymbols", false);

#[derive(Clone, Copy)]
pub(crate) struct Options {
    project_navigation:  Option<bool>,
    search:              bool,
    search_highlight:    bool,
    breadcrumbs:         bool,
    page_neighbors:      bool,
    primary_navigation:  bool,
    outline_in_sidebar:  bool,
    sidebar_sections:    bool,
    smart_symbols:       bool,
    footer_description:  bool,
    linked_content_tabs: bool,
    sidebar_follows_tab: bool,
}

impl Options {
    pub async fn read(plan: &Plan) -> Result<Self> {
        let profile = &plan.profile;
        Ok(Self {
            project_navigation:  Flag::stated(
                "projectNavigation",
                plan,
                profile,
            )
            .await?,
            search:              SITE_SEARCH.read(plan, profile).await?,
            search_highlight:    SEARCH_HIGHLIGHT.read(plan, profile).await?,
            breadcrumbs:         BREADCRUMBS.read(plan, profile).await?,
            page_neighbors:      PAGE_NEIGHBORS.read(plan, profile).await?,
            primary_navigation:  PRIMARY_NAVIGATION.read(plan, profile).await?,
            outline_in_sidebar:  OUTLINE_IN_SIDEBAR.read(plan, profile).await?,
            sidebar_sections:    SIDEBAR_SECTIONS.read(plan, profile).await?,
            smart_symbols:       SMART_SYMBOLS.read(plan, profile).await?,
            footer_description:  FOOTER_DESCRIPTION.read(plan, profile).await?,
            linked_content_tabs: LINKED_CONTENT_TABS
                .read(plan, profile)
                .await?,
            sidebar_follows_tab: SIDEBAR_FOLLOWS_TAB
                .read(plan, profile)
                .await?,
        })
    }

    /// Whether project pages show the generated page navigation bar: by
    /// default only when the header has no `tabs`, which lead to the same
    /// pages.
    pub fn project_navigation(self, tabs: bool) -> bool {
        self.project_navigation.unwrap_or(!tabs)
    }

    /// Whether the site publishes its search index, button and dialog.
    pub fn search(self) -> bool { self.search }

    /// Whether result pages highlight the query terms.
    pub fn search_highlight(self) -> bool { self.search_highlight }

    /// Whether pages show the breadcrumb trail.
    pub fn breadcrumbs(self) -> bool { self.breadcrumbs }

    /// Whether pages end with previous and next links.
    pub fn page_neighbors(self) -> bool { self.page_neighbors }

    /// Whether the primary navigation is shown as header tabs.
    pub fn primary_navigation(self) -> bool { self.primary_navigation }

    /// Whether the page outline ends the sidebar instead of following the
    /// page.
    pub fn outline_in_sidebar(self) -> bool { self.outline_in_sidebar }

    /// Whether the sidebar's top-level entries are expanded sections.
    pub fn sidebar_sections(self) -> bool { self.sidebar_sections }

    /// Whether the sidebar lists only the active tab's section.
    pub fn sidebar_follows_tab(self) -> bool { self.sidebar_follows_tab }

    /// The body attribute enabling shared content-tab choices.
    pub fn content_tabs_attribute(self) -> &'static str {
        if self.linked_content_tabs {
            " data-link-content-tabs"
        } else {
            ""
        }
    }

    /// Whether the generated footer shows the description of the project.
    pub fn footer_description(self) -> bool { self.footer_description }

    /// Whether prose presents typographic symbols.
    pub fn smart_symbols(self) -> bool { self.smart_symbols }
}
