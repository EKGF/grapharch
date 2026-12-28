//! Shared companion website shell for authored pages and generated reports.
use {
    super::{
        chapters::ActiveChapter,
        header::Header,
        navigation::NavigationRegion,
        repository_area::Area,
    },
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
};

pub(super) struct Page<'a> {
    pub report:           bool,
    pub home:             bool,
    pub panels:           &'a [String],
    pub presentation:     &'a super::project::Presentation,
    pub extra_head:       &'a str,
    pub title:            &'a str,
    pub id:               &'a str,
    pub navigation_owner: Option<&'a str>,
    pub fragment_count:   usize,
    pub prefix:           &'a str,
    pub navigation:       &'a str,
    pub breadcrumb_root:  Option<(&'a str, &'a str)>,
    pub breadcrumbs:      &'a str,
    /// The breadcrumb trail's last entry where it is not the page title.
    pub trail_label:      Option<&'a str>,
    pub heading:          &'a str,
    pub body:             &'a str,
    pub gallery:          &'a str,
    pub previous_next:    &'a str,
    pub outline:          &'a str,
    pub hidden:           super::page_regions::PageRegions,
    /// The decided href of the hero's background image.
    pub hero_background:  Option<&'a str>,
}

impl Page<'_> {
    pub(super) fn breadcrumb(&self, header: &Header) -> String {
        if self.home || !header.chrome.breadcrumbs() || self.hidden.breadcrumb()
        {
            return String::new();
        }
        let root = match self.breadcrumb_root {
            Some((label, route)) => {
                format!("<a href=\"{}\">{}</a>", esc(route), esc(label))
            },
            None => {
                format!(
                    "<a class=\"breadcrumb-home\" href=\"{}\" \
                     aria-label=\"Home\"><svg aria-hidden=\"true\" \
                     focusable=\"false\" viewBox=\"0 2 24 20\" fill=\"none\" \
                     stroke=\"currentColor\" stroke-width=\"2\" \
                     stroke-linecap=\"round\" stroke-linejoin=\"round\"><path \
                     d=\"m3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM9 \
                     21v-7h6v7\"/></svg></a>",
                    esc(if self.prefix.is_empty() {
                        "./"
                    } else {
                        self.prefix
                    })
                )
            },
        };
        format!(
            "<nav class=\"breadcrumbs\" aria-label=\"Breadcrumb\">{root}<span \
             aria-hidden=\"true\">/</span>{breadcrumbs}<span>{}</span></nav>",
            esc(self.trail_label.unwrap_or(self.title)),
            breadcrumbs = self.breadcrumbs,
        )
    }
}

pub(super) fn render(
    plan: &Plan,
    header: &Header,
    page: Page<'_>,
) -> anyhow::Result<String> {
    if header.theme.repository() {
        return super::repository_layout::render(plan, header, page);
    }
    let active = page.navigation_owner.unwrap_or(page.id);
    let project_title = &header.title;
    let version_chip = "";
    let repository = format!(
        "{}{}",
        header.pdf_download(page.prefix),
        header.repository
    );
    let Page {
        prefix,
        navigation,
        heading,
        gallery,
        previous_next,
        outline: page_outline,
        ..
    } = page;
    // A documentation identity skin keeps an introduction hero inside its
    // documentation layout, as Material's theme card banner.
    let hero_card = header.theme.documentation_identity() &&
        page.presentation.explicit_hero &&
        !page.presentation.landing &&
        !page.report;
    let project_page = (header
        .chapters
        .project_layout(page.id)
        .unwrap_or(header.theme.project()) ||
        page.presentation.explicit_hero) &&
        !page.report &&
        !header.chapters.contains(page.id) &&
        !hero_card;
    let report_chapter = header.chapter_issues.report_chapter(page.id);
    let repository_page = header.repository_area.is_some() &&
        (Area::contains(plan, page.id) ||
            report_chapter ==
                Some(
                    &grapharch_core::chapter::ChapterIri::repository(),
                ));
    let active_chapter = if repository_page {
        ActiveChapter::Repository
    } else {
        header.active_chapter(page.id)
    };
    let chapter_sidebar = if repository_page {
        Some(
            header
                .repository_area
                .as_ref()
                .expect("repository area is present")
                .navigation(plan, page.id, prefix),
        )
    } else if header.chapters.contains(page.id) {
        header.chapters.sidebar(page.id, prefix)?
    } else if let Some(chapter) = report_chapter.filter(|chapter| {
        **chapter != grapharch_core::chapter::ChapterIri::documentation() &&
            **chapter != grapharch_core::chapter::ChapterIri::repository()
    }) {
        Some(header.chapters.sidebar_of(chapter, page.id, prefix)?)
    } else if header.chrome.sidebar_follows_tab() &&
        header.chrome.primary_navigation()
    {
        header.navigation.tab_sidebar(active, prefix)
    } else {
        header
            .navigation
            .html(NavigationRegion::Sidebar, active, prefix)
    };
    let tab_sidebar = header.chrome.sidebar_follows_tab() &&
        header.chrome.primary_navigation();
    let without_sidebar = (header.navigation.sectioned() || tab_sidebar) &&
        chapter_sidebar.is_none();
    let layout = if without_sidebar && !gallery.is_empty() {
        "site-layout gallery-layout gallery-home"
    } else if project_page {
        "project-layout"
    } else if without_sidebar {
        "site-layout section-landing"
    } else if page.report {
        "site-layout report-layout"
    } else if gallery.is_empty() {
        "site-layout"
    } else {
        "site-layout gallery-layout"
    };
    let organization_identity = header.identity.brand_html(prefix);
    let identity_marks = header.identity.marks_html(prefix);
    let header_links = header.theme.links(
        header.identity.organization(),
        &header.links.html(prefix),
        super::theme::Controls {
            search:     if header.chrome.search() {
                super::search::button()
            } else {
                ""
            },
            repository: &repository,
            marks:      &identity_marks,
        },
    );
    // A header without organization identity or header links keeps its
    // controls on the product row, beside the title and sections.
    let community_row = header.theme.community() ||
        !header.identity.is_empty() ||
        !header.links.is_empty();
    let brand_context = if header.navigation.sectioned() {
        ""
    } else {
        "<span class=\"brand-context\">Documentation</span>"
    };
    let project_brand = header.with_family_menu(&format!(
        "<a class=\"brand\" \
         href=\"{prefix}\">{}{version_chip}{brand_context}</a>",
        esc(project_title),
    ));
    let header_content = if header.theme.project() ||
        (community_row && header.navigation.documentation)
    {
        format!(
            "<div class=\"community-header-row\"\
             >{organization_identity}{header_links}</div>"
        )
    } else if community_row {
        format!(
            "<div class=\"community-header-row\"\
             >{organization_identity}{header_links}</div><div \
             class=\"project-identity-row\">{project_brand}</div>"
        )
    } else if header.navigation.documentation {
        String::new()
    } else {
        format!("{project_brand}{header_links}")
    };
    let product_controls = if community_row { "" } else { &header_links };
    let primary_navigation =
        header.primary_navigation(page.id, active, prefix, active_chapter);
    let header_content = if let Some(umbrella) = &header.umbrella {
        super::umbrella_header::UmbrellaHeader {
            header,
            umbrella,
            prefix,
            tabs: &primary_navigation,
        }
        .html()
    } else if header.theme.documentation_identity() {
        super::documentation_header::DocumentationHeader {
            header,
            prefix,
            tabs: &primary_navigation,
        }
        .html()
    } else {
        header_content
    };
    // One footer frame for every page: the authored footer, or the footer
    // navigation's columns with the documentation home link and the profile's
    // notes.
    let footer = match &header.footer {
        Some(footer) => footer.html(prefix)?,
        None => {
            super::site_chrome::FooterFrame {
                variant: None,
                columns: &header
                    .navigation
                    .footer_columns(prefix)
                    .unwrap_or_default(),
                notes:   &format!(
                    "<p class=\"site-footer-note\"><a \
                     href=\"{prefix}\">Documentation home</a></p>{}",
                    header.footer_additions.own_notes_html(prefix)?
                ),
            }
            .html(prefix)
        },
    };

    let neighbors = if previous_next.is_empty() {
        String::new()
    } else {
        format!(
            "<nav class=\"page-neighbors\" aria-label=\"Adjacent \
             topics\">{previous_next}</nav>"
        )
    };
    let explicit_sidebar = chapter_sidebar;
    // The chapter's quality-issues report is the sidebar's last item.
    let quality_item = header.quality_item(page.id, repository_page, prefix);
    let primary_navigation =
        if header.theme.documentation_identity() || header.umbrella.is_some() {
            String::new()
        } else if header.navigation.sectioned() {
            format!(
                "<div class=\"project-identity-row \
                 documentation-product-row\"\
                 >{project_brand}{primary_navigation}{product_controls}</div>"
            )
        } else if header.navigation.documentation {
            format!(
                "<div class=\"project-identity-row \
                 documentation-product-row\"\
                 >{}{primary_navigation}{product_controls}</div>",
                header.with_family_menu(&format!(
                    "<a class=\"documentation-title\" href=\"{prefix}\">{}</a>",
                    esc(project_title)
                ))
            )
        } else {
            primary_navigation
        };
    let integrated_outline =
        if header.chrome.outline_in_sidebar() && !page.hidden.outline() {
            super::integrated_outline::IntegratedOutline::of(page_outline)
        } else {
            None
        };
    let resizable_sidebar = header.companion_sidebar_resizable();
    let rail_handle = if resizable_sidebar {
        super::sidebar_resize::HANDLE
    } else {
        ""
    };
    let mut parts = header.parts.of_page(prefix);
    let navigation_panel = if without_sidebar ||
        page.hidden.navigation() ||
        (project_page && header.navigation.documentation)
    {
        String::new()
    } else if let Some(sidebar) = explicit_sidebar {
        super::sidebar_panel::render(
            plan,
            &super::sidebar_panel::Contents {
                title:   "",
                menu:    &sidebar,
                outline: integrated_outline.as_ref(),
                end:     &quality_item,
            },
            super::sidebar_panel::Layout::Standard {
                sections: header.chrome.sidebar_sections(),
            },
            rail_handle,
            &mut parts,
        )
    } else if project_page && !header.chrome.project_navigation() {
        String::new()
    } else if project_page {
        format!(
            "<nav class=\"project-navigation\" \
             aria-label=\"Project\">{navigation}</nav>"
        )
    } else {
        super::sidebar_panel::render(
            plan,
            &super::sidebar_panel::Contents {
                title:   "",
                menu:    &format!(
                    "<nav aria-label=\"Documentation\">{navigation}</nav>"
                ),
                outline: None,
                end:     &quality_item,
            },
            super::sidebar_panel::Layout::Standard { sections: false },
            rail_handle,
            &mut parts,
        )
    };
    let search_dialog = if header.chrome.search() {
        super::search::dialog(prefix, header.chrome.search_highlight())
    } else {
        String::new()
    };
    let body = if project_page || hero_card {
        super::hero_media::HeroMedia {
            background: page.hero_background,
            icon:       page.presentation.hero_icon.as_deref(),
        }
        .apply(&super::project::sections(
            &format!("{heading}{}", page.body),
            page.panels,
            page.presentation,
        )?)?
    } else if page.presentation.presents_sections() && !page.report {
        // Section presentations, such as resource cards, apply in every
        // layout; the page keeps its own heading.
        super::project::sections(
            &format!("{heading}{}", page.body),
            page.panels,
            page.presentation,
        )?
    } else {
        page.body.into()
    };
    let heading = if project_page ||
        hero_card ||
        (page.presentation.presents_sections() && !page.report)
    {
        ""
    } else {
        heading
    };
    let trail = page.breadcrumb(header);
    let neighbors = if project_page || !header.chrome.page_neighbors() {
        String::new()
    } else {
        neighbors
    };
    let page_outline = if project_page ||
        page.hidden.outline() ||
        header.chrome.outline_in_sidebar()
    {
        ""
    } else {
        page_outline
    };
    let color_scheme = header.theme.color_scheme_head();
    let page_script = super::page_script::PageScript::of(header).head(prefix);
    let page_parts = parts.head();
    let body_attribute = if project_page && !header.theme.project() {
        if header.theme.documentation_identity() {
            " class=\"theme-ekgf ekgf-documentation project-website\""
        } else if header.theme.community() {
            " class=\"theme-ekgf project-website\""
        } else {
            " class=\"project-website\""
        }
    } else {
        header.theme.body_attribute()
    };
    let layout_attribute = if header.navigation.documentation {
        " data-layout=\"documentation\""
    } else {
        ""
    };
    let band_attribute = if header.status_band.shown() {
        " data-status-band"
    } else {
        ""
    };
    let status_band = header.status_band.html();
    Ok(format!(
        r##"<!doctype html>
<html lang="en"{html_attribute}><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{page_title} · {project_title}</title><meta name="generator" content="GraphArch"><meta name="grapharch-theme" content="{theme_iri}"><meta name="grapharch-revision" content="{revision}"><meta name="grapharch-target" content="{target}"><meta name="grapharch-page" content="{id}"><meta name="grapharch-fragment-count" content="{fragment_count}">{color_scheme}{page_script}{page_parts}{extra_head}<link rel="stylesheet" href="{prefix}style.css">{favicon}</head>
<body{body_attribute}{layout_attribute}{linked_tabs}{band_attribute}{decorations}><a class="skip-link" href="#main-content">Skip to content</a>{status_band}
<header class="site-header{header_class}" id="site-header">{header_content}{primary_navigation}</header>
<div class="{layout}">{navigation_panel}
<main id="main-content" tabindex="-1">{copy}{trail}<article>{heading}{body}{gallery}</article>{neighbors}</main>
{page_outline}</div>{footer}{search_dialog}<script>graphArch.navigation()</script>{back_to_top}{rail_script}</body></html>"##,
        theme_iri = esc(header.theme_iri.as_str()),
        favicon = header.favicon.html(prefix),
        extra_head = page.extra_head,
        copy = header.unofficial_copy.html(page.id),
        page_title = esc(page.title),
        project_title = esc(project_title),
        revision = esc(plan.revision.as_str()),
        target = esc(plan.target.as_str()),
        decorations = header.decorations.body_attributes(),
        linked_tabs = header.chrome.content_tabs_attribute(),
        back_to_top = super::back_to_top::BackToTop::html(),
        html_attribute = if resizable_sidebar {
            format!(
                " data-sidebar-width-property=\"{}\"",
                super::sidebar_resize::PROPERTY
            )
        } else {
            String::new()
        },
        rail_script = if resizable_sidebar {
            format!("<script src=\"{prefix}sidebar-resize.js\" defer></script>")
        } else {
            String::new()
        },
        header_class = if header.umbrella.is_some() {
            " umbrella-header"
        } else {
            ""
        },
        id = esc(page.id),
        fragment_count = page.fragment_count,
        body = body,
    ))
}
