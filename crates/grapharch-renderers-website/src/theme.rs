//! The bundled website skin a profile's theme lineage selects: stylesheet,
//! colour scheme support and font. Organization identity, header links and
//! footers are RDF on the profile or its themes; see `site_chrome`.
use {
    anyhow::Result,
    grapharch_core::theme::{Builtin, Lineage},
    grapharch_render_engine::model::Plan,
    std::path::Path,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Theme {
    Repository,
    Ekgf,
    EkgfProject,
    /// EKGF's documentation sites: identity row, tabs, EKGF footer.
    EkgfDocumentation,
    /// The ekgf.org apex: the Repository shell with the EKGF identity, its
    /// brand logo and identity marks in one header row.
    EkgfSite,
}

impl Theme {
    pub async fn read(plan: &Plan) -> Result<(Self, oxrdf::NamedNode)> {
        let lineage =
            Lineage::website(&plan.source, &plan.profile, &plan.project)
                .await?;
        let theme = match lineage.builtin() {
            Builtin::Repository |
            Builtin::Reader |
            Builtin::Specification |
            Builtin::Overview => Self::Repository,
            Builtin::Ekgf => Self::Ekgf,
            Builtin::EkgfProject => Self::EkgfProject,
            Builtin::EkgfDocumentation => Self::EkgfDocumentation,
            Builtin::EkgfSite => Self::EkgfSite,
        };
        Ok((theme, lineage.selected().clone()))
    }

    /// Whether the skin uses the Repository layout.
    pub fn repository(self) -> bool {
        matches!(self, Self::Repository | Self::EkgfSite)
    }

    /// Whether the Repository layout shows the organization identity in the
    /// top bar, the brand logo in place of the wordmark and the identity
    /// marks after the controls, instead of a row of its own.
    pub fn inline_identity(self) -> bool { self == Self::EkgfSite }

    /// Whether the skin offers the light/dark colour scheme toggle.
    pub fn color_scheme(self) -> bool {
        self.community() || self == Self::EkgfSite
    }

    /// Whether the header offers the companion PDF; a marketing website
    /// keeps its header to the site's sections.
    pub fn pdf_control(self) -> bool { self != Self::EkgfSite }

    /// Whether narrow windows fold the primary navigation into a menu
    /// button.
    pub fn navigation_menu(self) -> bool { self == Self::EkgfSite }

    /// The separator between the page title and the site title in the
    /// document title.
    pub fn title_separator(self) -> &'static str {
        if self == Self::EkgfSite {
            " | "
        } else {
            " · "
        }
    }

    /// Whether the skin bundles the Roboto font and the icon licenses.
    fn bundles_brand(self) -> bool {
        self.community() || self == Self::EkgfSite
    }

    /// The selector of the skin's root, where theme tokens apply.
    pub fn root(self) -> &'static str {
        if self.community() {
            ".theme-ekgf"
        } else {
            ":root"
        }
    }

    /// Whether the skin has the two-level header: the strip of a
    /// `ga:Umbrella`, if the website has one, above the site's own bar.
    pub fn umbrella_header(self) -> bool {
        matches!(self, Self::Ekgf | Self::EkgfProject)
    }

    /// Whether the skin can show the strip of a `ga:Umbrella` at all.
    pub fn umbrella_strip(self) -> bool {
        self.umbrella_header() || self == Self::Repository
    }

    pub fn project(self) -> bool { self == Self::EkgfProject }

    /// Whether the header draws GitHub with the outline mark of the
    /// ekgf.org header rather than the filled Octicon.
    pub fn outline_source_mark(self) -> bool {
        matches!(self, Self::EkgfProject | Self::EkgfSite)
    }

    pub fn community(self) -> bool {
        matches!(
            self,
            Self::Ekgf | Self::EkgfProject | Self::EkgfDocumentation
        )
    }

    /// Whether the header is the documentation identity row: brand logo,
    /// centred site title and identity marks above the tabs.
    pub fn documentation_identity(self) -> bool {
        self == Self::EkgfDocumentation
    }

    pub fn css(self) -> &'static str {
        match self {
            Self::Repository => {
                concat!(
                    include_str!("project.css"),
                    "\n",
                    include_str!("umbrella_strip.css")
                )
            },
            Self::EkgfSite => {
                concat!(
                    include_str!("project.css"),
                    "\n",
                    include_str!("color_scheme.css"),
                    "\n",
                    include_str!("ekgf_site_container.css"),
                    "\n",
                    include_str!("ekgf_site.css")
                )
            },
            Self::Ekgf => {
                concat!(
                    include_str!("ekgf.css"),
                    "\n",
                    include_str!("project.css"),
                    "\n",
                    include_str!("color_scheme.css"),
                    "\n",
                    include_str!("umbrella.css"),
                    "\n",
                    include_str!("ekgf_site_container.css"),
                    "\n",
                    include_str!("ekgf_edge_rule.css")
                )
            },
            Self::EkgfDocumentation => {
                concat!(
                    include_str!("ekgf.css"),
                    "\n",
                    include_str!("project.css"),
                    "\n",
                    include_str!("color_scheme.css"),
                    "\n",
                    include_str!("ekgf_site_container.css"),
                    "\n",
                    include_str!("ekgf_documentation.css")
                )
            },
            Self::EkgfProject => {
                concat!(
                    include_str!("ekgf.css"),
                    "\n",
                    include_str!("project.css"),
                    "\n",
                    include_str!("ekgf_project.css"),
                    "\n",
                    include_str!("color_scheme.css"),
                    "\n",
                    include_str!("umbrella.css"),
                    "\n",
                    include_str!("ekgf_site_container.css"),
                    "\n",
                    include_str!("ekgf_edge_rule.css")
                )
            },
        }
    }

    /// What the head of a page says about light and dark; the page script
    /// applies the reader's choice.
    pub fn color_scheme_head(self) -> &'static str {
        if self.color_scheme() {
            "<meta name=\"color-scheme\" content=\"light dark\">"
        } else {
            ""
        }
    }

    pub fn body_attribute(self) -> &'static str {
        match self {
            Self::Repository => " class=\"theme-repository\"",
            Self::EkgfSite => " class=\"theme-repository ekgf-site\"",
            Self::Ekgf => " class=\"theme-ekgf\"",
            Self::EkgfProject => " class=\"theme-ekgf project-website\"",
            Self::EkgfDocumentation => {
                " class=\"theme-ekgf ekgf-documentation\""
            },
        }
    }

    /// The header's controls: an optional menu of header links labelled
    /// for `organization`, then search, the colour scheme toggle of skins
    /// supporting it, the repository and identity marks.
    pub fn links(
        self,
        organization: Option<&str>,
        header_links: &str,
        controls: Controls<'_>,
    ) -> String {
        let menu = if header_links.is_empty() {
            String::new()
        } else {
            format!(
                "<details class=\"community-menu\" open><summary \
                 aria-label=\"Toggle site navigation\">Menu</summary><nav \
                 class=\"header-navigation\" \
                 aria-label=\"{}\">{header_links}</nav></details>",
                grapharch_render_engine::markup::html_escape(
                    organization.unwrap_or("Site")
                )
            )
        };
        let toggle = if self.color_scheme() {
            COLOR_TOGGLE
        } else {
            ""
        };
        format!(
            "{menu}<div class=\"site-links\">{}{toggle}{}{}</div>",
            controls.search, controls.repository, controls.marks
        )
    }

    pub async fn assets(
        self,
        stage: &Path,
        files: &mut Vec<String>,
    ) -> Result<()> {
        if !self.bundles_brand() {
            return Ok(());
        }
        async_fs_io::ensure_dir(stage.join("brand")).await?;
        // bounded: four fixed, bundled font and license assets.
        let assets: [(&str, &[u8]); 4] = [
            ("brand/roboto.ttf", grapharch_core::fonts::ROBOTO),
            (
                "brand/OFL.txt",
                grapharch_core::fonts::ROBOTO_LICENSE,
            ),
            (
                "brand/LUCIDE-LICENSE.txt",
                grapharch_core::icon::LUCIDE_LICENSE.as_bytes(),
            ),
            (
                "brand/NOTICE.txt",
                grapharch_core::fonts::ROBOTO_NOTICE,
            ),
        ];
        for (path, bytes) in assets {
            async_fs_io::write_bytes(stage.join(path), bytes).await?;
            files.push(path.into());
        }
        Ok(())
    }
}

/// The header controls every skin places after its links.
pub(super) struct Controls<'a> {
    pub search:     &'a str,
    pub repository: &'a str,
    pub marks:      &'a str,
}

pub(super) const COLOR_TOGGLE: &str =
    "<button class=\"color-scheme-toggle\" type=\"button\" aria-label=\"Dark \
     theme\" aria-pressed=\"false\" title=\"Use dark theme\"><svg \
     class=\"theme-moon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path \
     d=\"M20.5 13.3A8.5 8.5 0 0 1 10.7 3.5 8.5 8.5 0 1 0 20.5 \
     13.3Z\"/></svg><svg class=\"theme-sun\" viewBox=\"0 0 24 24\" \
     aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"4\"/><path d=\"M12 \
     2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 \
     5\"/></svg></button>";

#[cfg(test)]
#[path = "theme_container_tests.rs"]
mod container_tests;
