//! The site-wide chrome read once and shared by every generated page.
use {
    super::{header_links, metadata, navigation, site_chrome, theme},
    grapharch_render_engine::project_description::ProjectDescription,
};

pub(super) struct Header {
    pub(super) chapters:             std::sync::Arc<super::chapters::Chapters>,
    pub(super) repository_area:      Option<super::repository_area::Area>,
    // bounded: three footer guide links.
    pub(super) documentation:        Vec<(String, String)>,
    pub(super) pdf_file:             Option<String>,
    pub(super) theme_iri:            oxrdf::NamedNode,
    pub(super) repository_resources: String,
    pub(super) title:                String,
    pub(super) repository:           String,
    pub(super) theme:                theme::Theme,
    pub(super) identity:             site_chrome::SiteIdentity,
    pub(super) links:                header_links::Links,
    pub(super) metadata:             metadata::Metadata,
    pub(super) navigation:           navigation::Navigations,
    pub(super) chrome:               site_chrome::Options,
    pub(super) footer:               Option<site_chrome::SiteFooter>,
    pub(super) favicon:              site_chrome::Favicon,
    /// The profile's `ga:tagline`, shown beside the header title.
    pub(super) tagline:              Option<String>,
    /// What the generated footer says of the project.
    pub(super) description:          Option<ProjectDescription>,
    /// Columns the profile adds to the generated footer.
    pub(super) footer_additions:     super::footer_additions::FooterAdditions,
    pub(super) status_band:          site_chrome::StatusBand,
    /// The banner of a project that publishes an unofficial copy.
    pub(super) unofficial_copy:      super::unofficial_copy::CopyBanner,
    pub(super) decorations:          site_chrome::Decorations,
    /// The documented software project, when the repository was discovered.
    pub(super) software:             Option<super::software::Software>,
    /// The families of repositories beside the project's own.
    pub(super) family_menu:          Option<site_chrome::FamilyMenu>,
    /// The parent site whose strip tops the header.
    pub(super) umbrella:             Option<site_chrome::Umbrella>,
    /// Quality issues known before any page renders, by chapter; each
    /// chapter's sidebar ends with a link to its report.
    pub(super) chapter_issues:       super::chapter_issues::ChapterIssues,
    /// The Quality chapter, with the issues known before any page renders.
    pub(super) quality:              super::quality_chapter::QualityChapter,
    /// Large parts that pages have in common, such as the menu.
    pub(super) parts:                super::page_parts::PageParts,
}

impl Header {
    /// Whether the companion shell has a desktop sidebar width preference.
    pub(super) fn companion_sidebar_resizable(&self) -> bool {
        self.theme.umbrella_header()
    }

    /// The strip above the header, empty for a website without a parent.
    pub(super) fn strip_html(&self, prefix: &str) -> String {
        self.umbrella
            .as_ref()
            .map(|umbrella| {
                umbrella.strip_html(prefix, |brand| self.menu_beside(brand))
            })
            .unwrap_or_default()
    }

    /// `brand`, which names the website, with the menu of repository
    /// families beside it. A website with a parent has the menu in the strip.
    pub(super) fn with_family_menu(&self, brand: &str) -> String {
        if self.umbrella.is_some() {
            return brand.to_owned();
        }
        self.menu_beside(brand)
    }

    fn menu_beside(&self, brand: &str) -> String {
        match &self.family_menu {
            Some(menu) => {
                format!(
                    "<div class=\"family-brand\">{brand}{}</div>",
                    menu.html()
                )
            },
            None => brand.to_owned(),
        }
    }

    pub(super) fn primary_navigation(
        &self,
        id: &str,
        owner: &str,
        prefix: &str,
        active: super::chapters::ActiveChapter<'_>,
    ) -> String {
        if !self.chrome.primary_navigation() {
            return String::new();
        }
        let items = |documentation| {
            self.chapters
                .tab_links(prefix, active, super::chapters::TabSet {
                    documentation,
                    repository: self.repository_area.is_some(),
                    quality: self.quality.is_shown(),
                })
                .into_iter()
                .map(|tab| format!("<li>{tab}</li>"))
                .collect::<String>()
        };
        let generated = items(false);
        self.navigation
            .primary_html(id, owner, prefix, &generated)
            .unwrap_or_else(|| {
                if generated.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<nav class=\"primary-navigation\" aria-label=\"Main \
                         sections\"><ul>{}</ul></nav>",
                        items(true)
                    )
                }
            })
    }

    pub(super) fn pdf_download(&self, prefix: &str) -> String {
        self.pdf_file
            .as_deref()
            .map(|file| {
                grapharch_render_engine::pdf_download::website_link(
                    prefix, file,
                )
            })
            .unwrap_or_default()
    }

    /// The tab a page belongs to: a chapter report's chapter, else the
    /// page's own chapter.
    pub(super) fn active_chapter<'a>(
        &'a self,
        page: &'a str,
    ) -> super::chapters::ActiveChapter<'a> {
        if self.quality.contains(page) {
            return super::chapters::ActiveChapter::Quality;
        }
        match self.chapter_issues.report_chapter(page) {
            Some(chapter) => super::chapters::ActiveChapter::Chapter(chapter),
            None => super::chapters::ActiveChapter::Page(page),
        }
    }

    /// The chapter whose sidebar a page shows: a chapter report's chapter,
    /// Repository for a repository page, else the page's own chapter.
    pub(super) fn sidebar_chapter(
        &self,
        page: &str,
        repository_page: bool,
    ) -> grapharch_core::chapter::ChapterIri {
        if let Some(chapter) = self.chapter_issues.report_chapter(page) {
            return chapter.clone();
        }
        if repository_page {
            return grapharch_core::chapter::ChapterIri::repository();
        }
        self.chapters
            .chapter(page)
            .cloned()
            .unwrap_or_else(grapharch_core::chapter::ChapterIri::documentation)
    }

    /// The quality-issues item that ends the sidebar of `page`.
    pub(super) fn quality_item(
        &self,
        page: &str,
        repository_page: bool,
        prefix: &str,
    ) -> String {
        if self.quality.contains(page) {
            return String::new();
        }
        self.chapter_issues.sidebar_item(
            &self.sidebar_chapter(page, repository_page),
            page,
            prefix,
        )
    }

    pub(super) fn documentation_links(&self, prefix: &str) -> String {
        self.documentation
            .iter()
            .map(|(title, route)| {
                format!(
                    "<a href=\"{prefix}{}\">{}</a>",
                    grapharch_render_engine::markup::html_escape(route),
                    grapharch_render_engine::markup::html_escape(title)
                )
            })
            .collect()
    }
}
