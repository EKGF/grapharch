//! Header tabs: one per chapter with content, in catalogue order.
use {
    super::Chapters,
    grapharch_core::chapter::ChapterIri,
    grapharch_render_engine::markup::html_escape as esc,
};

/// The page whose chapter is the current tab.
#[derive(Clone, Copy)]
pub(crate) enum ActiveChapter<'a> {
    /// A selected page, in its placed chapter or Documentation.
    Page(&'a str),
    /// A page of the repository area.
    Repository,
    /// A page that belongs to a chapter without being one of its pages,
    /// such as the chapter's quality-issues report.
    Chapter(&'a ChapterIri),
    /// A page of the Quality chapter.
    Quality,
}

/// Which generated tabs a header shows.
#[derive(Clone, Copy)]
pub(crate) struct TabSet {
    /// Authored primary navigation replaces the Documentation tab.
    pub(crate) documentation: bool,
    /// The repository facts publish the Repository chapter.
    pub(crate) repository:    bool,
    /// The website has the Quality chapter.
    pub(crate) quality:       bool,
}

impl Chapters {
    fn active(&self, active: ActiveChapter<'_>) -> Option<ChapterIri> {
        match active {
            ActiveChapter::Page(page) if self.project.contains(page) => None,
            ActiveChapter::Page(page) => {
                Some(
                    self.chapter(page)
                        .cloned()
                        .unwrap_or_else(ChapterIri::documentation),
                )
            },
            ActiveChapter::Repository => Some(ChapterIri::repository()),
            ActiveChapter::Chapter(chapter) => Some(chapter.clone()),
            ActiveChapter::Quality => Some(ChapterIri::quality()),
        }
    }

    /// The tab links, each an `<a>` element, in chapter order.
    pub(crate) fn tab_links(
        &self,
        prefix: &str,
        active: ActiveChapter<'_>,
        tabs: TabSet,
    ) -> Vec<String> {
        self.links(prefix, active, |chapter| {
            if *chapter == ChapterIri::project() {
                // The header lists the project pages by their own titles.
                false
            } else if *chapter == ChapterIri::documentation() {
                // Beside a project home page the Documentation tab leads to
                // the README, even after authored primary navigation.
                (tabs.documentation || self.shortcuts.route(chapter).is_some()) &&
                    self.present.contains(chapter)
            } else if *chapter == ChapterIri::repository() {
                tabs.repository && self.omitted.shows(chapter)
            } else if *chapter == ChapterIri::quality() {
                tabs.quality
            } else {
                self.present.contains(chapter)
            }
        })
    }

    /// The chapters with the Repository chapter at `route`, and the Quality
    /// chapter at its own address.
    pub(crate) fn with_repository(
        mut self,
        route: &crate::repository_area::RepositoryRoute,
    ) -> Self {
        self.landings.insert(
            ChapterIri::repository(),
            route.overview().to_owned(),
        );
        self.landings.insert(
            ChapterIri::quality(),
            crate::quality_chapter::QualityChapter::route(),
        );
        self
    }

    /// The Repository and Quality tabs alone, for a header whose other tabs
    /// are authored.
    pub(crate) fn repository_tabs(
        &self,
        prefix: &str,
        active: ActiveChapter<'_>,
        repository: bool,
        quality: bool,
    ) -> String {
        self.links(prefix, active, |chapter| {
            (repository && *chapter == ChapterIri::repository()) ||
                (quality && *chapter == ChapterIri::quality())
        })
        .concat()
    }

    fn links(
        &self,
        prefix: &str,
        active: ActiveChapter<'_>,
        include: impl Fn(&ChapterIri) -> bool,
    ) -> Vec<String> {
        let active = self.active(active);
        self.catalogue
            .chapters()
            .iter()
            .filter(|chapter| include(&chapter.iri))
            .map(|chapter| {
                format!(
                    "<a href=\"{prefix}{}\"{}>{}</a>",
                    esc(self
                        .shortcuts
                        .route(&chapter.iri)
                        .or(self.landings.get(&chapter.iri).map(String::as_str))
                        .unwrap_or(chapter.route.as_str())),
                    if active.as_ref() == Some(&chapter.iri) {
                        " aria-current=\"page\""
                    } else {
                        ""
                    },
                    esc(self.label(&chapter.iri))
                )
            })
            .collect()
    }

    /// The Repository chapter's label, which the repository area shows.
    pub(crate) fn repository_label(&self) -> &str {
        self.catalogue
            .chapter(&ChapterIri::repository())
            .expect("the chapter catalogue declares the Repository chapter")
            .label
            .as_str()
    }
}
