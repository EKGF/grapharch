//! The ekgf.org site and the umbrella sites share one page container.
use super::Theme;

const CONTAINER: &str = include_str!("ekgf_site_container.css");
const SITE: &str = include_str!("ekgf_site.css");
const UMBRELLA: &str = include_str!("umbrella.css");
const EKGF: &str = include_str!("ekgf.css");
const DOCUMENTATION: &str = include_str!("ekgf_documentation.css");
const REPOSITORY: &str = include_str!("repository_site.css");

/// The gallery has no sidebar, yet it kept an empty column as wide as the
/// sidebar saved on another page.
#[test]
fn pages_without_a_sidebar_ignore_its_saved_width() {
    assert!(UMBRELLA.contains(
        "html body:has(>.umbrella-header):not(:has(.\
         site-navigation)){--grid-rail:var(--grid-rail-default)}"
    ));
    assert!(UMBRELLA.contains(
        ".site-layout.gallery-home>main{grid-column:1/-1;margin-inline-start:\
         var(--rail-text-inset)}"
    ));
}

/// Without these rules the general navigation styles pushed the Repository
/// tab to the far end, lowered every tab but the first and drew the marker of
/// the current tab twice. The ekgf.org site has its own tabs.
#[test]
fn project_page_tabs_line_up_with_the_chapter_tabs() {
    let tabs = "body:not(.ekgf-site) .repository-tabs>.primary-navigation";
    for rule in [
        "{flex:0 1 auto;width:auto;margin:0;padding:0;gap:inherit}",
        ">ul{gap:inherit}",
        " li{margin:0}",
        " a{display:flex;padding:3px 0 0;font-size:15px}",
        " a.active-section{box-shadow:none}",
    ] {
        assert!(
            REPOSITORY.contains(&format!("{tabs}{rule}")),
            "{rule}"
        );
    }
}

/// Every site on an origin shares the reader's saved sidebar width. A wide
/// sidebar on one site pushed the header's tabs aside on all the others.
#[test]
fn the_umbrella_header_ignores_the_saved_sidebar_width() {
    let columns: Vec<_> = UMBRELLA
        .lines()
        .filter(|line| {
            line.starts_with(".umbrella-header .header-grid{") &&
                line.contains("grid-template-columns:")
        })
        .collect();
    assert_eq!(columns.len(), 1);
    assert!(columns[0].contains(
        "grid-template-columns:var(--grid-rail-default) minmax(0,1fr) auto;"
    ));
    for line in UMBRELLA.lines() {
        assert!(
            !line.contains("--grid-rail-default:var("),
            "the default width is a fixed length: {line}"
        );
    }
}

/// A project page has another layout than a documentation page, and its title
/// was black on the dark blue banner.
#[test]
fn a_banner_title_is_white_in_each_layout() {
    let title = DOCUMENTATION
        .lines()
        .find(|line| line.contains("article .project-hero-introduction h1{"))
        .expect("a rule for the title");
    assert!(title.contains(":is(.site-layout,.project-layout) "));
    assert!(title.contains("color:#fff"));
}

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

#[test]
fn every_ekgf_landing_band_spans_the_container() {
    for band in [
        ".ekgf-site .project-hero-landing",
        ".ekgf-site .repository-content:has(.project-hero-landing) \
         .project-section",
        "body.theme-ekgf:not(.ekgf-documentation)>.project-layout \
         :is(.project-hero,.project-section,.project-navigation)",
    ] {
        assert!(CONTAINER.contains(band), "{band}");
    }
    assert!(CONTAINER.contains(
        "{--content-width:none;padding-inline:var(--site-text-start) \
         var(--site-container-inset)}"
    ));
}

#[test]
fn only_the_shared_container_sets_the_container_width() {
    for (name, css) in [
        ("ekgf_site.css", SITE),
        ("umbrella.css", UMBRELLA),
        ("ekgf.css", EKGF),
        ("ekgf_documentation.css", DOCUMENTATION),
        (
            "ekgf_edge_rule.css",
            include_str!("ekgf_edge_rule.css"),
        ),
        (
            "ekgf_project.css",
            include_str!("ekgf_project.css"),
        ),
        ("project.css", include_str!("project.css")),
        ("site_footer.css", include_str!("site_footer.css")),
        (
            "color_scheme.css",
            include_str!("color_scheme.css"),
        ),
    ] {
        for variable in ["--grid-max:", "--grid-gutter:"] {
            assert!(
                !css.contains(variable),
                "{name} overrides {variable}"
            );
        }
    }
}

#[test]
fn project_breadcrumbs_start_on_the_same_line_as_the_introduction() {
    assert!(CONTAINER.contains(
        "body.theme-ekgf:not(.ekgf-documentation)>.project-layout>main>.\
         breadcrumbs{padding-inline:var(--site-text-start) \
         var(--site-container-inset);"
    ));
}

#[test]
fn the_documentation_mark_overhangs_only_where_it_has_room() {
    let overhang = ".documentation-identity-row \
                    .identity-mark[data-edge-anchored]{transform:";
    assert_eq!(DOCUMENTATION.matches(overhang).count(), 1);
    let at = DOCUMENTATION.find(overhang).expect("the overhang rule");
    // Windows checkouts end lines with CRLF.
    let before = DOCUMENTATION[..at].trim_end();
    assert!(before.ends_with("@media(min-width:100em){"));
}

#[test]
fn the_ekgf_site_mark_overhangs_only_where_it_has_room() {
    let mark = ".repository-controls .identity-mark[data-edge-anchored]";
    for (name, css) in [("ekgf_site.css", SITE), ("container", CONTAINER)] {
        let mut rules = css.match_indices(mark);
        let (at, _) = rules.next().expect(name);
        assert!(
            rules.next().is_none(),
            "{name} has one overhang rule"
        );
        let query = css[..at].rfind("@media").expect(name);
        let query = &css[query..at];
        assert!(
            query.starts_with("@media(min-width:100em){"),
            "{name}"
        );
        assert!(
            !query.contains('}'),
            "{name}: the rule left its query"
        );
    }
}
