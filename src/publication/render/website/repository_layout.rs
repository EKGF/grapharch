//! Shared responsive chrome for repository documentation and canonical facts.
use {
    super::{
        chapters::{ActiveChapter, TabSet},
        header::Header,
        repository_area::Area,
        shell,
    },
    crate::publication::{
        chapter::ChapterIri,
        render::{markup::html_escape as esc, model::Plan},
        repository::topic::Topic,
    },
    anyhow::Result,
};

pub(super) fn render(
    plan: &Plan,
    header: &Header,
    page: shell::Page<'_>,
) -> Result<String> {
    let prefix = page.prefix;
    let topic = Area::topic(plan, page.id);
    // The full quality-issues report and the Repository chapter's own
    // report join the Repository chapter of a site that has one.
    let report_chapter = header.chapter_issues.report_chapter(page.id);
    let repository_page = (Area::contains(plan, page.id) &&
        (header.repository_area.is_some() ||
            !Area::is_quality_report(plan, page.id))) ||
        (header.repository_area.is_some() &&
            report_chapter == Some(&ChapterIri::repository()));
    let chapter_page = header.chapters.contains(page.id);
    let active_chapter = if repository_page {
        ActiveChapter::Repository
    } else {
        header.active_chapter(page.id)
    };
    let built_in_nav = if repository_page {
        let mut nav = String::from("<ul>");
        for item in Topic::ALL {
            nav.push_str(&format!(
                "<li><a href=\"{prefix}{}\"{}>{}</a></li>",
                item.route(),
                if Some(item) == topic {
                    " aria-current=\"page\""
                } else {
                    ""
                },
                esc(item.title())
            ));
        }
        nav.push_str("</ul>");
        nav
    } else {
        page.navigation.into()
    };
    let active = page.navigation_owner.unwrap_or(page.id);
    let follows_tab = header.chrome.sidebar_follows_tab() &&
        header.chrome.primary_navigation();
    let configured_sidebar = if chapter_page {
        header.chapters.sidebar(page.id, prefix)?
    } else if let Some(chapter) = report_chapter.filter(|chapter| {
        **chapter != ChapterIri::documentation() &&
            **chapter != ChapterIri::repository()
    }) {
        Some(header.chapters.sidebar_of(chapter, page.id, prefix)?)
    } else if follows_tab {
        header.navigation.tab_sidebar(active, prefix)
    } else {
        header.navigation.html_context(
            super::navigation::NavigationRegion::Sidebar,
            page.id,
            active,
            prefix,
        )
    };
    let hidden_sidebar = page.hidden.navigation() ||
        (!repository_page &&
            (header.navigation.sectioned() || follows_tab) &&
            configured_sidebar.is_none());
    let mut nav = if repository_page {
        format!("<nav aria-label=\"Repository\">{built_in_nav}</nav>")
    } else {
        configured_sidebar.unwrap_or_else(|| {
            // Pages bring their grouped sidebar; a report brings one list.
            if built_in_nav.starts_with("<ul") {
                format!(
                    "<nav aria-label=\"Documentation\">{built_in_nav}</nav>"
                )
            } else {
                built_in_nav
            }
        })
    };
    if !hidden_sidebar &&
        !page.hidden.outline() &&
        header.chrome.outline_in_sidebar() &&
        let Some(outline) =
            super::integrated_outline::IntegratedOutline::of(page.outline)
    {
        nav = outline.place(&nav);
    }
    // The chapter's quality-issues report is the sidebar's last item.
    nav.push_str(&header.quality_item(page.id, repository_page, prefix));
    let search = if header.chrome.search() {
        super::search::button()
    } else {
        ""
    };
    let dialog = if header.chrome.search() {
        super::search::dialog(prefix, header.chrome.search_highlight())
    } else {
        String::new()
    };
    let body_attr = header.theme.body_attribute();
    let status_band = header.status_band.html();
    let band_attribute = if header.status_band.shown() {
        " data-status-band"
    } else {
        ""
    };
    let title = esc(&header.title);
    let presented = if (page.presentation.explicit_hero ||
        page.presentation.presents_sections()) &&
        !page.report
    {
        Some(super::project::sections(
            &format!("{}{}", page.heading, page.body),
            page.panels,
            page.presentation,
        )?)
    } else {
        None
    };
    let heading = if presented.is_some() {
        ""
    } else {
        page.heading
    };
    let body = presented.as_deref().unwrap_or(page.body);
    let trail = if chapter_page &&
        header.chrome.breadcrumbs() &&
        !page.breadcrumbs.is_empty()
    {
        format!(
            "<nav class=\"breadcrumbs code-breadcrumbs\" \
             aria-label=\"Breadcrumb\">{}{}</nav>",
            page.breadcrumbs,
            esc(page.trail_label.unwrap_or(page.title))
        )
    } else {
        String::new()
    };
    let neighbors =
        if header.chrome.page_neighbors() && !page.previous_next.is_empty() {
            format!(
                "<nav class=\"page-neighbors\" aria-label=\"Adjacent \
                 pages\">{}</nav>",
                page.previous_next
            )
        } else {
            String::new()
        };
    let outline = if page.hidden.outline() || header.chrome.outline_in_sidebar()
    {
        ""
    } else {
        page.outline
    };
    // A chapter sidebar titles each section itself; repeating the
    // chapter name, which the current tab shows, would be redundant.
    let sidebar_title = if chapter_page {
        String::new()
    } else if repository_page {
        format!(
            "<p class=\"repository-eyebrow\"><a href=\"{prefix}{}\">Project \
             information</a></p>",
            Area::ROUTE
        )
    } else {
        // The Documentation sidebar titles its own groups, if any.
        String::new()
    };
    let primary_navigation = if header.chrome.primary_navigation() {
        // An authored primary tree replaces the Documentation tab; the
        // other sections' tabs follow it, the Repository tab last.
        let inline: String = header
            .chapters
            .tab_links(prefix, active_chapter, TabSet {
                documentation: false,
                repository:    false,
            })
            .iter()
            .map(|tab| format!("<li>{tab}</li>"))
            .collect();
        let repository_tab = if header.repository_area.is_some() {
            header.chapters.repository_tab(prefix, active_chapter)
        } else {
            String::new()
        };
        match header
            .navigation
            .primary_html(page.id, active, prefix, &inline)
        {
            Some(authored) => {
                format!(
                    "<div class=\"repository-tabs\"\
                     >{authored}{repository_tab}</div>"
                )
            },
            None => {
                format!(
                    "<nav class=\"repository-tabs\" aria-label=\"Main \
                     sections\">{}</nav>",
                    header
                        .chapters
                        .tab_links(prefix, active_chapter, TabSet {
                            documentation: true,
                            repository:    header.repository_area.is_some(),
                        })
                        .concat()
                )
            },
        }
    } else {
        String::new()
    };
    let sidebar = if hidden_sidebar {
        String::new()
    } else {
        format!(
            r#"<aside class="site-navigation repository-sidebar" data-project="{project}" data-target="{target}"><div class="repository-sidebar-content">{sidebar_title}{nav}</div><div id="sidebar-resize" class="sidebar-resize" role="separator" tabindex="0" aria-label="Resize sidebar" aria-orientation="vertical" aria-valuemin="180" aria-valuemax="560" aria-valuenow="240" title="Drag to resize. Arrow keys adjust the width; Enter resets it."></div></aside>"#,
            project = esc(plan.project.as_str()),
            target = esc(plan.target.as_str())
        )
    };
    let sidebar_state = if hidden_sidebar {
        " data-sidebar-hidden"
    } else {
        ""
    };
    let footer =
        super::repository_footer::RepositoryFooter { header, prefix }.html()?;
    let header_links = header.links.html(prefix);
    let organization = if header.identity.is_empty() && header_links.is_empty()
    {
        String::new()
    } else {
        format!(
            "<div class=\"repository-identity-row\">{brand}<nav \
             aria-label=\"{label}\">{header_links}</nav><div \
             class=\"identity-marks\">{marks}</div></div>",
            brand = header.identity.brand_html(prefix),
            label = esc(header.identity.organization().unwrap_or("Site")),
            marks = header.identity.marks_html(prefix),
        )
    };
    Ok(format!(
        r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{page_title} · {title}</title><meta name="generator" content="GraphArch"><meta name="grapharch-theme" content="{theme_iri}"><meta name="grapharch-page" content="{id}"><meta name="grapharch-revision" content="{revision}"><meta name="grapharch-target" content="{target}"><meta name="grapharch-fragment-count" content="{fragment_count}">{extra}<link rel="stylesheet" href="{prefix}style.css">{favicon}</head><body{body_attr}{band_attribute}{linked_tabs}{decorations}>{status_band}<div class="repository-site" data-repository-project="{project}" data-sidebar-width-property="--sidebar-width"{sidebar_state}><a class="skip-link" href="#main-content">Skip to content</a><header class="repository-header">{organization}<div class="repository-topbar">{wordmark}{primary_navigation}<div class="repository-controls">{search}{pdf}{source}</div></div></header><div class="repository-frame">{sidebar}<div class="repository-content"><main id="main-content" tabindex="-1"><article>{trail}{heading}{body}</article>{gallery}{neighbors}</main>{outline}</div></div>{footer}{dialog}</div><script>{navigation_script}</script>{back_to_top}<script src="{prefix}sidebar-resize.js" defer></script></body></html>"##,
        theme_iri = esc(header.theme_iri.as_str()),
        favicon = header.favicon.html(prefix),
        wordmark = match header.tagline.as_deref() {
            Some(tagline) =>
                format!(
                    "<span class=\"repository-title\"><a \
                     class=\"repository-wordmark\" \
                     href=\"{prefix}\">{title}</a><span \
                     class=\"repository-tagline\">{}</span></span>",
                    esc(tagline)
                ),
            None =>
                format!(
                    "<a class=\"repository-wordmark\" \
                     href=\"{prefix}\">{title}</a>"
                ),
        },
        page_title = esc(page.title),
        id = esc(page.id),
        revision = esc(plan.revision.as_str()),
        fragment_count = page.fragment_count,
        project = esc(plan.project.as_str()),
        target = esc(plan.target.as_str()),
        extra = page.extra_head,
        source = header.repository,
        decorations = header.decorations.body_attributes(),
        linked_tabs = header.chrome.content_tabs_attribute(),
        pdf = header.pdf_download(prefix),
        gallery = page.gallery,
        back_to_top = super::back_to_top::BackToTop::html(),
        navigation_script = include_str!("nav.js")
    ))
}
