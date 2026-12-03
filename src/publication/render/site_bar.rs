//! The thin site bar atop a specification edition published inside a
//! website: the site's name, a link back to its Specs section, and a version
//! switcher when the specification has several editions. The specification
//! keeps its own layout below the bar.
use super::markup::html_escape as esc;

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
    pub site:     String,
    /// The website's home page.
    pub home:     String,
    /// The Specs section: its landing page, or the website home when the
    /// section has no landing page.
    pub specs:    String,
    /// The editions of this specification, in display order; empty when it
    /// has only this one.
    // bounded: a specification's capped editions.
    pub versions: Vec<SiteBarVersion>,
}

/// The bar's style, carried with the bar so the specification's own
/// stylesheet is unchanged.
const STYLE: &str = include_str!("site_bar.css");

impl SiteBar {
    /// The bar's HTML for a page whose path to the edition root is `root`,
    /// such as `""` or `"../"`.
    pub(super) fn html(&self, root: &str) -> String {
        let versions = if self.versions.len() > 1 {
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
                "<label class=\"site-bar-version\"><span>Version</\
                 span><select \
                 onchange=\"location.href=this.value\">{options}</select></\
                 label>"
            )
        } else {
            String::new()
        };
        format!(
            "<style>{STYLE}</style><nav class=\"site-bar\" \
             aria-label=\"Website\"><a class=\"site-bar-title\" \
             href=\"{root}{}\">{}</a><a class=\"site-bar-back\" \
             href=\"{root}{}\">← Specs</a>{versions}</nav>",
            esc(&self.home),
            esc(&self.site),
            esc(&self.specs)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{SiteBar, SiteBarVersion};

    fn bar(versions: Vec<SiteBarVersion>) -> SiteBar {
        SiteBar {
            site: "Example".into(),
            home: "../../../index.html".into(),
            specs: "../../index.html".into(),
            versions,
        }
    }

    #[test]
    fn links_back_relative_to_the_page() {
        let html = bar(Vec::new()).html("../");
        assert!(
            html.contains("href=\"../../../../index.html\">Example</a>"),
            "{html}"
        );
        assert!(
            html.contains("href=\"../../../index.html\">← Specs</a>"),
            "{html}"
        );
        assert!(!html.contains("<select"), "{html}");
    }

    #[test]
    fn switches_between_several_versions() {
        let html = bar(vec![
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
        ])
        .html("");
        assert!(
            html.contains("<option value=\"../v1/index.html\">1.0</option>"),
            "{html}"
        );
        assert!(
            html.contains(
                "<option value=\"index.html\" selected>Develop</option>"
            ),
            "{html}"
        );
    }
}
