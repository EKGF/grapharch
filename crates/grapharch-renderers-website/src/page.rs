//! One authored page: its selected fragments rendered inside the site shell.
use {
    super::{
        catalog::Catalog,
        gallery,
        header::Header,
        markdown,
        project,
        report::Report,
        shell,
    },
    anyhow::{Context, Result, ensure},
    grapharch_render_engine::{markup::html_escape as esc, model::Plan},
    oxrdf::NamedNode,
    std::path::Path,
};

/// What every authored page of one website shares.
#[derive(Clone, Copy)]
pub(super) struct PageWriter<'a> {
    pub(super) plan:               &'a Plan,
    pub(super) stage:              &'a Path,
    pub(super) catalog:            &'a Catalog,
    pub(super) header:             &'a Header,
    pub(super) ontology_downloads:
        &'a super::ontology_downloads::OntologyDownloads,
}

impl PageWriter<'_> {
    /// Write the page owning `fragments`, whose concatenated Markdown is
    /// `body`, and record its output path in `files`.
    pub(super) async fn write(
        self,
        id: &NamedNode,
        body: &str,
        fragments: &[NamedNode],
        files: &mut Vec<String>,
        tab_files: &mut usize,
    ) -> Result<()> {
        let Self { plan, stage, catalog, header, ontology_downloads } = self;
        let page = catalog.page(id)?;
        let path = if page.asset {
            page.route.clone()
        } else {
            format!("{}index.html", page.route)
        };
        let output = stage.join(&path);
        async_fs_io::ensure_dir(output.parent().ok_or_else(|| {
            anyhow::anyhow!("website artifact has no parent")
        })?)
        .await?;
        ensure!(
            !page.binary,
            "binary artifacts must be selected as plan assets"
        );
        if let Some(area) = &header.repository_area &&
            !page.asset
        {
            let prefix = "../".repeat(page.route.matches('/').count());
            if let Some(target) = area.alias(&page.route, &prefix) {
                let html = format!(
                    "<!doctype html><html lang=\"en\"><meta \
                     charset=\"utf-8\"><meta http-equiv=\"refresh\" \
                     content=\"0;url={}\"><link rel=\"canonical\" \
                     href=\"{}\"><title>Repository information</title><a \
                     href=\"{}\">Repository information</a></html>",
                    esc(&target),
                    esc(&target),
                    esc(&target)
                );
                async_fs_io::write_bytes(output, (html).as_ref()).await?;
                files.push(path);
                return Ok(());
            }
        }
        if page.asset {
            async_fs_io::write_bytes(output, (body).as_ref()).await?;
        } else {
            let first = fragments.first().ok_or_else(|| {
                anyhow::anyhow!("website page has no fragments")
            })?;
            let last = fragments.last().unwrap();
            let contextual =
                grapharch_render_engine::content_blocks::enclosing(
                    plan, first, last, body,
                )
                .await?;
            let mut content = markdown::render(
                &contextual,
                page,
                catalog,
                header.chrome.smart_symbols(),
            )
            .with_context(|| format!("failed to render {}", page.source))?;
            // An ontology page publishes its file and serializations beside
            // itself; only the page itself, not its tab variants, links them.
            let mut alternates = String::new();
            if let Some(published) = ontology_downloads
                .publish(plan, catalog, page, stage)
                .await?
            {
                content.html.push_str(&published.html);
                alternates = published.head;
                files.extend(published.files);
            }
            let mut tabs = super::tab_routes::slugs(&content.html)
                .with_context(|| page.source.clone())?;
            if catalog.claimed_tabs.contains(&page.route) {
                // Another page has the address of one of them.
                tabs.clear();
            }
            let metadata = header
                .metadata
                .head(plan, catalog, &header.title, page, stage, files)
                .await?;
            self.write_document(
                page,
                page,
                content,
                fragments.len(),
                &format!(
                    "{}{alternates}",
                    Self::tab_head(
                        &metadata,
                        (!tabs.is_empty()).then_some("./")
                    )
                ),
                files,
            )
            .await?;
            for slug in tabs {
                let mut variant = page.clone();
                variant.route = format!("{}{slug}/", page.route);
                let path = format!("{}index.html", variant.route);
                ensure!(
                    !super::social_card::owns(&variant.route) &&
                        !super::page_parts::owns(&variant.route) &&
                        !catalog.routes.contains_key(&variant.route) &&
                        !files.iter().any(|file| file == &path),
                    "inline tab route collides with a published artifact: \
                     {path}"
                );
                ensure!(
                    *tab_files < super::budget::ALIASES,
                    "website exceeds the inline tab route budget"
                );
                let output = stage.join(&path);
                async_fs_io::ensure_dir(
                    output.parent().expect("tab output parent"),
                )
                .await?;
                let content = markdown::render_tab(
                    &contextual,
                    &variant,
                    catalog,
                    header.chrome.smart_symbols(),
                )?;
                self.write_document(
                    page,
                    &variant,
                    content,
                    fragments.len(),
                    &Self::tab_head(&metadata, Some("../")),
                    files,
                )
                .await?;
                files.push(path);
                *tab_files += 1;
            }
        }
        files.push(path);
        Ok(())
    }

    fn tab_head(metadata: &str, tab_base: Option<&str>) -> String {
        let mut extra_head = metadata.to_owned();
        if let Some(base) = tab_base {
            extra_head.push_str(&format!(
                "<meta name=\"grapharch-tab-base\" content=\"{base}\">"
            ));
        }
        extra_head
    }

    async fn write_document(
        self,
        canonical: &super::catalog::Page,
        page: &super::catalog::Page,
        mut content: markdown::Content,
        fragment_count: usize,
        extra_head: &str,
        files: &mut Vec<String>,
    ) -> Result<()> {
        let Self { plan, stage, catalog, header, .. } = self;
        let id = &page.id;
        // Its address is another one when an authored page has its own.
        if id ==
            &grapharch_core::dataset::identity("section-landing", &[
                plan.project.as_str(),
                grapharch_core::chapter::ChapterIri::specs()
                    .as_named_node()
                    .as_str(),
            ])
        {
            super::specs_family::render(plan, &page.route, &mut content.html)
                .await?;
        }
        let prefix = "../".repeat(page.route.matches('/').count());
        // The repository layout titles real groupings only; other
        // layouts keep their one tree.
        let navigation = if header.theme.repository() {
            catalog.grouped_navigation(id, &prefix)?
        } else {
            catalog.navigation(id, &prefix)?
        };
        let gallery = gallery::render(plan, catalog, id, &prefix).await?;
        for detail in gallery
            .details
            .iter()
            .filter(|_| page.route == canonical.route)
        {
            let route = format!("{}.html", detail.slug);
            ensure!(
                !files.contains(&route) &&
                    !catalog.pages.values().any(|p| p.route == route),
                "showcase detail route collision: {route}"
            );
            Report {
                slug:             &detail.slug,
                title:            &detail.title,
                body:             detail.body.as_bytes(),
                navigation_owner: Some(id.as_str()),
                breadcrumb_root:  Some(("Showcase", &catalog.page(id)?.route)),
            }
            .write(plan, stage, catalog, header)
            .await?;
            files.push(route);
        }
        let mut outline = String::new();
        for heading in &content.headings {
            if heading.level > 1 && heading.level <= 3 {
                outline.push_str(&format!(
                    "<a class=\"depth-{}\" href=\"#{}\">{}</a>",
                    heading.level,
                    esc(&heading.anchor),
                    esc(&heading.title)
                ));
            }
        }
        let rail = catalog.rails.of(id);
        // The rail takes the place of the outline beside the content.
        let page_outline = if outline.is_empty() || rail.is_some() {
            String::new()
        } else {
            format!(
                "<aside class=\"page-outline\"><nav aria-label=\"On this \
                 page\"><strong>On this page</strong>{outline}</nav></aside>"
            )
        };
        let mut breadcrumbs = String::new();
        let trail_label =
            super::page_regions::breadcrumb_label(plan, id).await?;
        for ancestor in catalog.ancestors(id)? {
            let label =
                super::page_regions::breadcrumb_label(plan, &ancestor.id)
                    .await?;
            breadcrumbs.push_str(&format!(
                "<a href=\"{prefix}{}\">{}</a><span \
                 aria-hidden=\"true\">/</span>",
                esc(&ancestor.route),
                esc(label.as_deref().unwrap_or(&ancestor.title))
            ));
        }
        let previous_next = if !catalog.chapters.contains(id.as_str()) &&
            let Some((authored_breadcrumbs, neighbors)) =
                header.navigation.context(id.as_str(), &prefix)
        {
            breadcrumbs = authored_breadcrumbs;
            neighbors
        } else {
            catalog.previous_next(id, &prefix)?
        };
        let heading = if content.headings.first().is_some_and(|h| h.level == 1)
        {
            String::new()
        } else {
            format!("<h1>{}</h1>", esc(&page.title))
        };
        let heading = if let Some(rail) = &rail {
            content.html = rail.around(
                &format!("{heading}{}", content.html),
                page,
                &content.headings,
                catalog,
            );
            String::new()
        } else {
            heading
        };
        if let Some(pages) = catalog.section_pages(id, &prefix) {
            content.html.push_str(&pages);
        }
        let panels = project::panels(plan, id).await?;
        let presentation = project::Presentation::read(plan, id).await?;
        for anchor in
            presentation.features.iter().chain(&presentation.timelines)
        {
            ensure!(
                content
                    .headings
                    .iter()
                    .any(|h| h.level == 2 && h.anchor == *anchor),
                "presentation section {anchor} is not a level-two heading"
            );
        }
        // The page title's anchor selects the cards after the introduction.
        for anchor in &presentation.resources {
            ensure!(
                content.headings.iter().any(|h| {
                    matches!(h.level, 1 | 2) && h.anchor == *anchor
                }),
                "resource section {anchor} is not the page title or a \
                 level-two heading"
            );
        }
        // A level-three anchor styles that card's surface.
        for anchor in presentation.styles.keys() {
            ensure!(
                content.headings.iter().any(|h| {
                    matches!(h.level, 1..=3) && h.anchor == *anchor
                }),
                "section style {anchor} is not the page title or a level-two \
                 or level-three heading"
            );
        }
        for anchor in presentation.icons.keys() {
            ensure!(
                content.headings.iter().any(|h| {
                    matches!(h.level, 2..=4) && h.anchor == *anchor
                }),
                "card icon {anchor} is not a level-two, level-three or \
                 level-four heading"
            );
        }
        for anchor in &panels {
            ensure!(
                content.headings.iter().any(|heading| {
                    heading.level == 2 && heading.anchor == *anchor
                }),
                "panel section {anchor} is not a level-two page heading"
            );
        }
        let hidden = super::page_regions::PageRegions::read(plan, id).await?;
        let hero_background = match &presentation.hero_image {
            Some(image) => {
                super::remote_images::RemoteImageUse::href(
                    image, page, catalog, &prefix,
                )?
            },
            None => None,
        };
        let html = shell::render(plan, header, shell::Page {
            hidden,
            hero_background: hero_background.as_deref(),
            panels: &panels,
            presentation: &presentation,
            extra_head,
            report: false,
            home: canonical.route.is_empty(),
            title: &page.title,
            id: id.as_str(),
            navigation_owner: page
                .parent
                .as_ref()
                .filter(|_| page.hidden)
                .map(NamedNode::as_str),
            breadcrumb_root: None,
            fragment_count,
            prefix: &prefix,
            navigation: &navigation,
            breadcrumbs: &breadcrumbs,
            trail_label: trail_label.as_deref(),
            heading: &heading,
            body: &match self
                .catalog
                .last_updated
                .get(&page.source)
                // A landing page, like a marketing page, has no source dates.
                .filter(|_| !hidden.dates() && !presentation.landing)
            {
                Some(date) => {
                    format!("{}{}", content.html, date.html())
                },
                None => content.html.clone(),
            },
            gallery: &gallery.html,
            previous_next: if hidden.neighbors() {
                ""
            } else {
                &previous_next
            },
            outline: &page_outline,
        })?;
        let output = stage.join(format!("{}index.html", page.route));
        async_fs_io::write_bytes(output, html.as_ref()).await?;
        Ok(())
    }
}
