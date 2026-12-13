//! The thin site bar atop a specification edition published inside a
//! website: the site's brand and name linking home, a link back to its Specs
//! section, and a version switcher when the specification has several
//! editions. The bar spans the specification's content column, wears the
//! website's skin, and leaves the specification's own layout unchanged.
use super::{markup::html_escape as esc, site_bar_skin::SiteBarSkin};

/// One edition the version switcher offers.
#[derive(Clone, Debug)]
pub struct SiteBarVersion {
    /// The edition's title.
    pub title:   String,
    /// The edition's `index.html`, relative to this edition's root.
    pub href:    String,
    /// Whether this is the edition the bar is shown on.
    pub current: bool,
}

/// The website context of an embedded specification edition. Every link is
/// relative to the edition's root folder.
#[derive(Clone, Debug)]
pub struct SiteBar {
    /// The website's title.
    pub site:      String,
    /// The website's root folder, such as `"../../"`.
    pub site_root: String,
    /// The Specs chapter: its landing page, or the website home when the
    /// section has no landing page.
    pub specs:     String,
    /// The editions of this specification, in display order; empty when it
    /// has only this one.
    // bounded: a specification's capped editions.
    pub versions: Vec<SiteBarVersion>,
    /// The website's skin: its brand logo, font and colour tokens.
    pub skin:      SiteBarSkin,
}

/// The bar's layout, carried with the bar so the specification's own
/// stylesheet is unchanged.
const STYLE: &str = include_str!("site_bar.css");

impl SiteBar {
    /// The bar's HTML for a page whose path to the edition root is `root`,
    /// such as `""` or `"../"`.
    pub(in crate::publication::renderers) fn html(&self, root: &str) -> String {
        let site_root = format!("{root}{}", self.site_root);
        format!(
            "<style>{STYLE}{skin}</style><nav class=\"site-bar\" \
             aria-label=\"Website\"><div class=\"site-bar-row\"><a \
             class=\"site-bar-title\" \
             href=\"{site_root}index.html\">{logo}<span>{}</span></a><a \
             class=\"site-bar-back\" href=\"{root}{}\">← \
             {chapter}</a>{versions}</div></nav>",
            esc(&self.site),
            esc(&self.specs),
            chapter = if self.specs.ends_with("/spec/index.html") {
                "Specs"
            } else {
                "Spec"
            },
            skin = self.skin.css(&site_root),
            logo = self.skin.logo_html(&site_root),
            versions = self.versions_html(root),
        )
    }

    /// The version switcher, or nothing for a single edition.
    fn versions_html(&self, root: &str) -> String {
        if self.versions.len() <= 1 {
            return String::new();
        }
        let options: String = self
            .versions
            .iter()
            .map(|version| {
                format!(
                    "<option value=\"{root}{}\"{}>{}</option>",
                    esc(&version.href),
                    if version.current { " selected" } else { "" },
                    esc(&version.title)
                )
            })
            .collect();
        format!(
            "<label class=\"site-bar-version\"><span>Version</span><select \
             onchange=\"location.href=this.value\">{options}</select></label>"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{SiteBar, SiteBarSkin, SiteBarVersion};

    fn bar(versions: Vec<SiteBarVersion>, skin: SiteBarSkin) -> SiteBar {
        SiteBar {
            site: "Example".into(),
            site_root: "../../../".into(),
            specs: "../../index.html".into(),
            versions,
            skin,
        }
    }

    fn plain() -> SiteBarSkin { SiteBarSkin::new(false, None, String::new()) }

    #[test]
    fn one_row_of_brand_back_link_and_versions() {
        let html = bar(Vec::new(), plain()).html("../");
        assert!(
            html.contains(
                "<nav class=\"site-bar\" aria-label=\"Website\"><div \
                 class=\"site-bar-row\"><a class=\"site-bar-title\" \
                 href=\"../../../../index.html\"><span>Example</span></a><a \
                 class=\"site-bar-back\" href=\"../../../index.html\">← \
                 Spec</a></div></nav>"
            ),
            "{html}"
        );
        assert!(!html.contains("<select"), "{html}");
        assert!(
            html.contains("@media print{.site-bar{display:none"),
            "{html}"
        );
    }

    #[test]
    fn switches_between_several_versions() {
        let html = bar(
            vec![
                SiteBarVersion {
                    title:   "1.0".into(),
                    href:    "../v1/index.html".into(),
                    current: false,
                },
                SiteBarVersion {
                    title:   "Develop".into(),
                    href:    "index.html".into(),
                    current: true,
                },
            ],
            plain(),
        )
        .html("");
        assert!(
            html.contains(
                "Spec</a><label \
                 class=\"site-bar-version\"><span>Version</span><select \
                 onchange=\"location.href=this.value\"><option \
                 value=\"../v1/index.html\">1.0</option><option \
                 value=\"index.html\" \
                 selected>Develop</option></select></label></div></nav>"
            ),
            "{html}"
        );
    }

    #[test]
    fn wears_the_website_brand_font_and_tokens() {
        let skin = SiteBarSkin::new(
            true,
            Some(super::super::site_bar_skin::SiteBarLogo::new(
                "brand/mark.svg".into(),
                true,
            )),
            ".site-bar{--accent:#123456}".into(),
        );
        let html = bar(Vec::new(), skin).html("../");
        assert!(
            html.contains(
                "href=\"../../../../index.html\"><img \
                 src=\"../../../../brand/mark.svg\" alt=\"\"><span>Example"
            ),
            "{html}"
        );
        assert!(
            html.contains("url(\"../../../../brand/roboto.ttf\")"),
            "{html}"
        );
        assert!(
            html.contains(".site-bar{--accent:#123456}"),
            "{html}"
        );
    }
}
