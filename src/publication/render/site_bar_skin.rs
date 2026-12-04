//! The website skin a specification's site bar wears, so the bar reads as
//! the website's header: the site's brand logo, the skin's header font and
//! its light and dark colour tokens, refined by the site's theme tokens.
use super::markup::html_escape as esc;

/// The site's brand logo.
#[derive(Clone, Debug)]
pub struct SiteBarLogo {
    /// The image, relative to the website root unless `site_relative` is
    /// false.
    src:           String,
    site_relative: bool,
}

impl SiteBarLogo {
    pub(super) fn new(src: String, site_relative: bool) -> Self {
        Self { src, site_relative }
    }

    fn src(&self, site_root: &str) -> String {
        if self.site_relative {
            format!("{site_root}{}", self.src)
        } else {
            self.src.clone()
        }
    }
}

/// The website skin of a specification's site bar.
#[derive(Clone, Debug)]
pub struct SiteBarSkin {
    /// Whether the website wears a community skin: Roboto, and a dark
    /// colour scheme.
    community: bool,
    logo:      Option<SiteBarLogo>,
    /// The site's theme tokens, scoped to the bar.
    tokens:    String,
}

/// The repository skin's header tokens and font.
const REPOSITORY: &str = ".site-bar{--ink:#182b35;--muted:#526670;--line:#\
                          dce5e5;--accent:#116659;--paper:#fff;font-family:\
                          system-ui,-apple-system,BlinkMacSystemFont,\"Segoe \
                          UI\",sans-serif}";

/// The community skins' light and dark header tokens.
const COMMUNITY: &str =
    ".site-bar{--ink:#333338;--muted:#62626d;--line:#e4e4e7;--accent:#4051b5;\
     --paper:#fff;font-family:Roboto,Arial,Helvetica,sans-serif}@media \
     (prefers-color-scheme:dark){html \
     .site-bar{--ink:#e4e4e7;--muted:#b4b4bf;--line:#42424d;--accent:#a8b2ff;\
     --paper:#141419;color-scheme:dark}}";

impl SiteBarSkin {
    pub(super) fn new(
        community: bool,
        logo: Option<SiteBarLogo>,
        tokens: String,
    ) -> Self {
        Self { community, logo, tokens }
    }

    /// The skin's stylesheet for a page whose path to the website root is
    /// `site_root`.
    pub(super) fn css(&self, site_root: &str) -> String {
        if self.community {
            format!(
                "@font-face{{font-family:Roboto;src:url(\"{}brand/roboto.ttf\"\
                 ) format(\"truetype\");font-style:normal;font-weight:100 \
                 900;font-display:swap}}{COMMUNITY}{}",
                esc(site_root),
                self.tokens
            )
        } else {
            format!("{REPOSITORY}{}", self.tokens)
        }
    }

    /// The brand logo beside the site title, or nothing.
    pub(super) fn logo_html(&self, site_root: &str) -> String {
        self.logo
            .as_ref()
            .map(|logo| {
                format!(
                    "<img src=\"{}\" alt=\"\">",
                    esc(&logo.src(site_root))
                )
            })
            .unwrap_or_default()
    }
}
