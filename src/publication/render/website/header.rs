//! The site-wide chrome read once and shared by every generated page.
use super::{header_links, metadata, navigation, site_chrome, theme};

pub(super) struct Header {
    pub(super) sections: std::sync::Arc<super::site_sections::SiteSections>,
    pub(super) repository_area:      Option<super::repository_area::Area>,
    // bounded: three footer guide links.
    pub(super) documentation:        Vec<(String, String)>,
    pub(super) pdf_file:             Option<String>,
    pub(super) theme_iri:            oxrdf::NamedNode,
    pub(super) repository_resources: String,
    pub(super) generated_on:         chrono::NaiveDate,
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
    /// Columns the profile adds to the generated footer.
    pub(super) footer_additions:     super::footer_additions::FooterAdditions,
    pub(super) status_band:          site_chrome::StatusBand,
    pub(super) decorations:          site_chrome::Decorations,
    /// The documented software project, when the repository was discovered.
    pub(super) software:             Option<super::software::Software>,
    /// The project family whose strip tops the two-level header.
    pub(super) umbrella:             Option<site_chrome::Umbrella>,
    /// Quality issues known before any page renders; the Repository section
    /// and the footer link the quality-issues report when there are any.
    pub(super) quality_issues:       usize,
}

impl Header {
    pub(super) fn primary_navigation(
        &self,
        id: &str,
        owner: &str,
        prefix: &str,
    ) -> String {
        if !self.chrome.primary_navigation() {
            return String::new();
        }
        let active = super::site_sections::ActiveSection::Page(id);
        let items = |documentation| {
            self.sections
                .tab_links(prefix, active, super::site_sections::TabSet {
                    documentation,
                    repository: false,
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
            .map(|file| super::super::pdf_download::website_link(prefix, file))
            .unwrap_or_default()
    }

    /// The Repository topic links, and the quality-issues report when
    /// `quality` and there are issues.
    pub(super) fn repository_links(
        &self,
        prefix: &str,
        quality: bool,
    ) -> String {
        if self.repository_area.is_none() {
            return String::new()
        }
        let mut links: String =
            crate::publication::repository::topic::Topic::ALL
                .into_iter()
                .map(|topic| {
                    format!(
                        "<a href=\"{prefix}{}\">{}</a>",
                        topic.route(),
                        super::super::markup::html_escape(topic.title())
                    )
                })
                .collect();
        if quality {
            links.push_str(&self.quality_link(prefix));
        }
        links
    }

    /// A link to the quality-issues report with its count, or nothing when
    /// the publication has no issues.
    pub(super) fn quality_link(&self, prefix: &str) -> String {
        if self.quality_issues == 0 {
            return String::new()
        }
        format!(
            "<a href=\"{prefix}{}\">{}</a>",
            crate::publication::render::QUALITY_REPORT,
            self.quality_title()
        )
    }

    /// The report's navigation title, with its issue count.
    pub(super) fn quality_title(&self) -> String {
        format!("Quality issues ({})", self.quality_issues)
    }

    pub(super) fn documentation_links(&self, prefix: &str) -> String {
        self.documentation
            .iter()
            .map(|(title, route)| {
                format!(
                    "<a href=\"{prefix}{}\">{}</a>",
                    super::super::markup::html_escape(route),
                    super::super::markup::html_escape(title)
                )
            })
            .collect()
    }
}
