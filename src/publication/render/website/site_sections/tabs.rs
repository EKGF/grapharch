//! Header tabs: one per section with content, in catalogue order.
use {
    super::SiteSections,
    crate::publication::{
        render::markup::html_escape as esc,
        site_section::SectionIri,
    },
};

/// The page whose section is the current tab.
#[derive(Clone, Copy)]
pub(in crate::publication::render::website) enum ActiveSection<'a> {
    /// A selected page, in its placed section or Documentation.
    Page(&'a str),
    /// A page of the repository area.
    Repository,
}

/// Which generated tabs a header shows.
#[derive(Clone, Copy)]
pub(in crate::publication::render::website) struct TabSet {
    /// Authored primary navigation replaces the Documentation tab.
    pub(in crate::publication::render::website) documentation: bool,
    /// The repository facts publish the Repository section.
    pub(in crate::publication::render::website) repository:    bool,
}

impl SiteSections {
    fn active(&self, active: ActiveSection<'_>) -> Option<SectionIri> {
        match active {
            ActiveSection::Page(page) if self.project.contains(page) => None,
            ActiveSection::Page(page) => {
                Some(
                    self.section(page)
                        .cloned()
                        .unwrap_or_else(SectionIri::documentation),
                )
            },
            ActiveSection::Repository => Some(SectionIri::repository()),
        }
    }

    /// The tab links, each an `<a>` element, in section order.
    pub(in crate::publication::render::website) fn tab_links(
        &self,
        prefix: &str,
        active: ActiveSection<'_>,
        tabs: TabSet,
    ) -> Vec<String> {
        self.links(prefix, active, |section| {
            if *section == SectionIri::project() {
                // The header lists the project pages by their own titles.
                false
            } else if *section == SectionIri::documentation() {
                // Beside a project home page the Documentation tab leads to
                // the README, even after authored primary navigation.
                (tabs.documentation || self.shortcuts.route(section).is_some()) &&
                    self.present.contains(section)
            } else if *section == SectionIri::repository() {
                tabs.repository
            } else {
                self.present.contains(section)
            }
        })
    }

    /// The Repository tab alone, for a header whose other tabs are authored.
    pub(in crate::publication::render::website) fn repository_tab(
        &self,
        prefix: &str,
        active: ActiveSection<'_>,
    ) -> String {
        self.links(prefix, active, |section| {
            *section == SectionIri::repository()
        })
        .concat()
    }

    fn links(
        &self,
        prefix: &str,
        active: ActiveSection<'_>,
        include: impl Fn(&SectionIri) -> bool,
    ) -> Vec<String> {
        let active = self.active(active);
        self.catalogue
            .sections()
            .iter()
            .filter(|section| include(&section.iri))
            .map(|section| {
                format!(
                    "<a href=\"{prefix}{}\"{}>{}</a>",
                    esc(self
                        .shortcuts
                        .route(&section.iri)
                        .unwrap_or(section.route.as_str())),
                    if active.as_ref() == Some(&section.iri) {
                        " aria-current=\"page\""
                    } else {
                        ""
                    },
                    esc(&section.label)
                )
            })
            .collect()
    }

    /// The Repository section's label, which the repository area shows.
    pub(in crate::publication::render::website) fn repository_label(
        &self,
    ) -> &str {
        self.catalogue
            .section(&SectionIri::repository())
            .expect("the section catalogue declares the Repository section")
            .label
            .as_str()
    }
}
