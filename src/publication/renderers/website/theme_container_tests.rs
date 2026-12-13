//! The ekgf.org site and the umbrella sites share one page container.
use super::Theme;

const CONTAINER: &str = include_str!("ekgf_site_container.css");
const SITE: &str = include_str!("ekgf_site.css");
const UMBRELLA: &str = include_str!("umbrella.css");
const EKGF: &str = include_str!("ekgf.css");
const DOCUMENTATION: &str = include_str!("ekgf_documentation.css");

#[test]
fn every_ekgf_website_theme_carries_the_shared_container() {
    for theme in [
        Theme::EkgfSite,
        Theme::Ekgf,
        Theme::EkgfProject,
        Theme::EkgfDocumentation,
    ] {
        assert!(theme.css().contains(CONTAINER));
    }
    for variable in [
        "--grid-max:",
        "--grid-gutter:",
        "--site-container-inset:max(var(--grid-gutter),",
    ] {
        assert!(CONTAINER.contains(variable), "{variable}");
    }
}

#[test]
fn the_ekgf_site_places_header_content_and_footer_in_the_container() {
    for rule in [
        ".ekgf-site \
         .repository-topbar{box-sizing:border-box;max-width:var(--grid-max);\
         padding-inline:var(--grid-gutter);",
        ".ekgf-site \
         .site-footer-inner{max-width:none;padding-inline:\
         calc(var(--site-container-inset) + var(--site-text-inset)) \
         var(--site-container-inset)}",
        ".ekgf-site .project-hero-landing{padding:clamp(4rem,8vw,8rem) \
         var(--site-container-inset);",
        ".ekgf-site .repository-content:has(.project-hero-landing) \
         .project-section{padding-inline:var(--site-container-inset)}",
        "main>article{max-width:none;margin:0;padding:6rem \
         var(--site-container-inset);",
    ] {
        assert!(SITE.contains(rule), "{rule}");
    }
}

#[test]
fn no_theme_restates_the_container_width() {
    for (name, css) in [
        ("ekgf_site.css", SITE),
        ("umbrella.css", UMBRELLA),
        ("ekgf.css", EKGF),
        ("ekgf_documentation.css", DOCUMENTATION),
    ] {
        for magic in [
            "max-width:1440px",
            "max-width:74rem",
            "max-width:93rem",
            "max-width:96rem",
            "padding-inline:40px",
            "padding-inline:28px",
            "padding-inline:20px",
            "padding:0 40px",
            "--grid-width:var(--content-width)",
            "--documentation-gutter:.7rem",
        ] {
            assert!(!css.contains(magic), "{name} restates {magic}");
        }
    }
}
