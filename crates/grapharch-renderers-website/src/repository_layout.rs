//! Shared responsive chrome for repository documentation and canonical facts.
use {
    super::{
        chapters::{ActiveChapter, TabSet},
        header::Header,
        repository_area::Area,
        shell,
        site_chrome::Umbrella,
    },
    anyhow::Result,
    grapharch_core::chapter::ChapterIri,
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
};

/// The button that shows the primary navigation in a narrow window; the
/// theme's stylesheet hides it where the sections fit in the header.
const NAVIGATION_MENU: &str =
    "<button class=\"navigation-menu-toggle\" type=\"button\" \
     aria-label=\"Site navigation\" aria-expanded=\"false\" \
     onclick=\"this.setAttribute('aria-expanded',this.getAttribute('\
     aria-expanded')!=='true')\"><svg viewBox=\"0 0 24 24\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" \
     aria-hidden=\"true\"><path d=\"M4 6h16M4 12h16M4 18h16\"/></svg></button>";

pub(super) fn render(
    plan: &Plan,
    header: &Header,
    page: shell::Page<'_>,
) -> Result<String> {
    let prefix = page.prefix;
    // The Repository chapter's own report joins that chapter.
    let report_chapter = header.chapter_issues.report_chapter(page.id);
    let repository_page = Area::contains(plan, page.id) ||
        (header.repository_area.is_some() &&
            report_chapter == Some(&ChapterIri::repository()));
    let chapter_page = header.chapters.contains(page.id);
    let active_chapter = if repository_page {
        ActiveChapter::Repository
    } else {
        header.active_chapter(page.id)
    };
    let active = page.navigation_owner.unwrap_or(page.id);
    let follows_tab = header.chrome.sidebar_follows_tab() &&
        header.chrome.primary_navigation();
    let configured_sidebar =
        if let Some(sidebar) = header.quality.sidebar(page.id, prefix) {
            Some(sidebar)
        } else if chapter_page {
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
    let navigation = page.navigation;
    let nav = if repository_page {
        header
            .repository_area
            .as_ref()
            .expect("repository area is present")
            .navigation(plan, page.id, prefix)
    } else {
        configured_sidebar.unwrap_or_else(|| {
            // Pages bring their grouped sidebar; a report brings one list.
            if navigation.starts_with("<ul") {
                format!("<nav aria-label=\"Documentation\">{navigation}</nav>")
            } else {
                navigation.to_owned()
            }
        })
    };
    let integrated_outline =
        if header.chrome.outline_in_sidebar() && !page.hidden.outline() {
            super::integrated_outline::IntegratedOutline::of(page.outline)
        } else {
            None
        };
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
    let trail = page.breadcrumb(header);
    let neighbors = if header.chrome.page_neighbors() &&
        !page.hidden.neighbors() &&
        !page.previous_next.is_empty()
    {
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
        super::sidebar_tree::heading(
            &super::sidebar_tree::SidebarLink {
                id:      "repository-information",
                route:   header
                    .repository_area
                    .as_ref()
                    .map_or("repository/", |area| area.route.overview()),
                label:   "Project information",
                current: false.into(),
                hint:    None,
                note:    None,
            }
            .anchor(prefix),
        )
    } else {
        // The Documentation sidebar titles its own groups, if any.
        String::new()
    };
    let primary_navigation = if header.chrome.primary_navigation() {
        // An authored primary tree replaces the Documentation tab; the
        // other sections' tabs follow it, those about the repository last.
        let inline: String = header
            .chapters
            .tab_links(prefix, active_chapter, TabSet {
                documentation: false,
                repository:    false,
                quality:       false,
            })
            .iter()
            .map(|tab| format!("<li>{tab}</li>"))
            .collect();
        let repository_tabs = header.chapters.repository_tabs(
            prefix,
            active_chapter,
            header.repository_area.is_some(),
            header.quality.is_shown(),
        );
        match header
            .navigation
            .primary_html(page.id, active, prefix, &inline)
        {
            Some(authored) => {
                format!(
                    "<div class=\"repository-tabs\"\
                     >{authored}{repository_tabs}</div>"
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
                            quality:       header.quality.is_shown(),
                        })
                        .concat()
                )
            },
        }
    } else {
        String::new()
    };
    let mut parts = header.parts.of_page(prefix);
    let sidebar = if hidden_sidebar {
        String::new()
    } else {
        super::sidebar_panel::render(
            plan,
            &super::sidebar_panel::Contents {
                title:   &sidebar_title,
                menu:    &nav,
                outline: integrated_outline.as_ref(),
                // The chapter's quality-issues report is the last item.
                end:     &header.quality_item(page.id, repository_page, prefix),
            },
            super::sidebar_panel::Layout::Repository,
            super::sidebar_resize::HANDLE,
            &mut parts,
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
    let inline_identity =
        header.theme.inline_identity() && !header.identity.is_empty();
    // A strip with the marks of the parent shows those of the website too.
    let own_identity = !inline_identity &&
        !header.identity.is_empty() &&
        !header.umbrella.as_ref().is_some_and(Umbrella::has_marks);
    let organization = if !own_identity && header_links.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"repository-identity-row\">{brand}<nav \
             aria-label=\"{label}\">{header_links}</nav><div \
             class=\"identity-marks\">{marks}</div></div>",
            brand = if own_identity {
                header.identity.brand_html(prefix)
            } else {
                String::new()
            },
            label = esc(header.identity.organization().unwrap_or("Site")),
            marks = if own_identity {
                header.identity.marks_html(prefix)
            } else {
                String::new()
            },
        )
    };
    let strip = header.strip_html(prefix);
    Ok(format!(
        r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{page_title}{title_separator}{title}</title><meta name="generator" content="GraphArch"><meta name="grapharch-theme" content="{theme_iri}"><meta name="grapharch-page" content="{id}"><meta name="grapharch-revision" content="{revision}"><meta name="grapharch-target" content="{target}"><meta name="grapharch-fragment-count" content="{fragment_count}">{color_scheme}{page_script}{page_parts}{extra}<link rel="stylesheet" href="{prefix}style.css">{favicon}</head><body{body_attr}{frame_attribute}{band_attribute}{linked_tabs}{decorations}>{status_band}<div class="repository-site" data-repository-project="{project}" data-sidebar-width-property="--sidebar-width"{sidebar_state}><a class="skip-link" href="#main-content">Skip to content</a><header class="repository-header">{strip}{organization}<div class="repository-topbar">{wordmark}{primary_navigation}<div class="repository-controls">{search}{toggle}{pdf}{source}{marks}{menu}</div></div></header><div class="repository-frame">{sidebar}<div class="repository-content"><main id="main-content" tabindex="-1">{copy}<article>{trail}{heading}{body}</article>{gallery}{neighbors}</main>{outline}</div></div>{footer}{dialog}</div><script>graphArch.navigation()</script>{back_to_top}<script src="{prefix}sidebar-resize.js" defer></script></body></html>"##,
        theme_iri = esc(header.theme_iri.as_str()),
        title_separator = header.theme.title_separator(),
        color_scheme = header.theme.color_scheme_head(),
        page_script = super::page_script::PageScript::of(header).head(prefix),
        page_parts = parts.head(),
        frame_attribute = page.hidden.frame_attribute(),
        toggle = if header.theme.color_scheme() {
            super::theme::COLOR_TOGGLE
        } else {
            ""
        },
        menu = if header.theme.navigation_menu() &&
            !primary_navigation.is_empty()
        {
            NAVIGATION_MENU
        } else {
            ""
        },
        favicon = header.favicon.html(prefix),
        wordmark = header.with_family_menu(&match header.tagline.as_deref() {
            _ if inline_identity => header.identity.brand_html(prefix),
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
        }),
        page_title = esc(page.title),
        id = esc(page.id),
        revision = esc(plan.revision.as_str()),
        fragment_count = page.fragment_count,
        project = esc(plan.project.as_str()),
        target = esc(plan.target.as_str()),
        extra = page.extra_head,
        copy = header.unofficial_copy.html(page.id),
        source = header.repository,
        marks = if inline_identity {
            format!(
                "<span class=\"identity-marks\">{}</span>",
                header.identity.marks_html(prefix)
            )
        } else {
            String::new()
        },
        decorations = header.decorations.body_attributes(),
        linked_tabs = header.chrome.content_tabs_attribute(),
        pdf = if header.theme.pdf_control() {
            header.pdf_download(prefix)
        } else {
            String::new()
        },
        gallery = page.gallery,
        back_to_top = super::back_to_top::BackToTop::html()
    ))
}
