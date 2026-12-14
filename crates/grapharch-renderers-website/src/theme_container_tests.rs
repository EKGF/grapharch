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
         var(--site-text-start) var(--site-container-inset)}",
        ".ekgf-site \
         .project-hero-landing{padding-block:clamp(4rem,8vw,8rem);\
         padding-inline:var(--site-text-start) var(--site-container-inset);",
        ".ekgf-site .repository-content:has(.project-hero-landing) \
         .project-section{padding-inline:var(--site-text-start) \
         var(--site-container-inset)}",
        "main>article{max-width:none;margin:0;padding:6rem \
         var(--site-container-inset) 6rem var(--site-text-start);",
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

#[test]
fn the_ekgf_site_wordmark_starts_on_the_page_text_line_at_every_width() {
    assert!(CONTAINER.contains(
        "--site-text-start:calc(var(--site-container-inset) + \
         var(--site-text-inset))"
    ));
    let brand = ".ekgf-site .repository-topbar \
                 .brand-identity[data-edge-anchored]{transform:none;\
                 margin-left:calc(var(--site-text-inset) - (1 - \
                 var(--edge-anchor)) * (var(--edge-mark) + \
                 var(--edge-mark-gap)))}";
    let at = CONTAINER.find(brand).expect("the ekgf.org brand rule");
    // Outside every media query: the overhang applies at every width.
    let before = &CONTAINER[..at];
    assert_eq!(
        before.matches('{').count(),
        before.matches('}').count()
    );
}
