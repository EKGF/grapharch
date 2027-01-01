//! The website pass: authored pages in placement order, then generated
//! reports, selected assets, search and route aliases.
use {
    super::{
        budget,
        catalog::Catalog,
        external_redirects::ExternalRedirects,
        header::Header,
        header_links,
        interactive_svg,
        metadata,
        navigation,
        own_links::OwnLinks,
        page::PageWriter,
        redirects::Aliases,
        report::Report,
        repository,
        search,
        site_chrome,
        theme,
    },
    anyhow::{Result, ensure},
    grapharch_core::{
        build_policy::IssueLedger,
        placed_address::PlacedAddress,
    },
    grapharch_render_engine::{
        content::Entries,
        later_links::LaterLinks,
        model::{Plan, title},
        project_description::ProjectDescription,
    },
    std::{collections::HashMap, path::Path, time::Instant},
};

pub async fn write(
    plan: &mut Plan,
    stage: &Path,
) -> Result<(Vec<String>, Catalog)> {
    let started = Instant::now();
    let mut catalog = Catalog::read(plan).await?;
    tracing::debug!(
        phase = "website-catalog",
        elapsed_ms = started.elapsed().as_millis(),
        routes = catalog.pages.len()
    );
    let interactive_files =
        interactive_svg::prepare(plan, &mut catalog, stage).await?;
    tracing::debug!(
        phase = "website-interactive-projections",
        elapsed_ms = started.elapsed().as_millis(),
        files = interactive_files.len()
    );
    ensure!(
        catalog
            .pages
            .values()
            .filter(|p| !p.asset && !catalog.chapters.contains(p.id.as_str()))
            .count() <=
            grapharch_core::AUTHORED_MAX_PAGES,
        "the website has more than {} authored pages",
        grapharch_core::AUTHORED_MAX_PAGES
    );
    let artifacts = budget::ArtifactBudget::new(
        catalog.pages.values().filter(|page| !page.asset).count(),
        catalog.pages.values().filter(|page| page.asset).count(),
        interactive_files.len(),
    )?;
    let (theme, theme_iri) = theme::Theme::read(plan).await?;
    let chrome = site_chrome::Options::read(plan).await?;
    let tokens = site_chrome::ThemeTokens::read(plan).await?;
    let theme_tokens = tokens.css(theme.root())?;
    let status_band =
        site_chrome::StatusBand::read(plan, tokens.flag("statusRibbon")?)
            .await?;
    let unofficial_copy =
        super::unofficial_copy::CopyBanner::read(plan, &catalog).await?;
    let mut files = vec![
        "style.css".to_owned(),
        ".nojekyll".into(),
        "404.html".into(),
    ];
    files.extend(interactive_files);
    let keywords = plan
        .conformance
        .css(
            plan,
            grapharch_core::theme_builtin::Builtin::Reader,
        )
        .await?;
    async_fs_io::write_bytes(
        stage.join("style.css"),
        (format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{keywords}{}",
            concat!(
                include_str!("style.css"),
                "\n",
                include_str!("repository_site.css")
            ),
            const_format::concatcp!(
                grapharch_render_engine::shared_assets::CALLOUTS_CSS,
                grapharch_render_engine::shared_assets::DIAGRAMS_CSS,
                grapharch_render_engine::shared_assets::INLINE_CODE_CSS
            ),
            grapharch_render_engine::shared_assets::PROVENANCE_CSS,
            theme.css(),
            include_str!("documentation.css"),
            include_str!("search.css"),
            include_str!("family_menu.css"),
            include_str!("gallery.css"),
            concat!(
                include_str!("page_parts.css"),
                include_str!("site_footer.css"),
                include_str!("site_pdf.css")
            ),
            const_format::concatcp!(
                include_str!("back_to_top.css"),
                grapharch_render_engine::shared_assets::ONTOLOGY_CARD_CSS,
                super::page_rail::CSS,
                include_str!("outline.css"),
                include_str!("sections.css"),
                super::unofficial_copy::CopyBanner::CSS
            ),
            format_args!("\n{theme_tokens}")
        ))
        .as_ref(),
    )
    .await?;
    theme.assets(stage, &mut files).await?;
    async_fs_io::write_bytes(stage.join(".nojekyll"), ("").as_ref()).await?;
    async_fs_io::write_bytes(
        stage.join("404.html"),
        format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta \
             name=\"robots\" content=\"noindex,follow\"><meta \
             name=\"viewport\" \
             content=\"width=device-width,initial-scale=1\"><title>Page not \
             found</title>{}<h1>Page not found</h1><p>Use the documentation \
             navigation to find this topic.</p></html>",
            unofficial_copy.standalone()
        )
        .as_ref(),
    )
    .await?;
    let sources = site_chrome::ChromeSources::read(plan).await?;
    let identity =
        site_chrome::SiteIdentity::read(plan, &sources, &catalog.bases).await?;
    identity.assets(stage, &mut files).await?;
    let family_menu = site_chrome::FamilyMenu::read(plan).await?;
    let umbrella = site_chrome::ParentStrip {
        plan,
        sources: &sources,
        catalog: &catalog,
        theme,
        theme_iri: &theme_iri,
        identity: &identity,
        family_menu: family_menu.as_ref(),
    }
    .read()
    .await?;
    if let Some(umbrella) = &umbrella {
        umbrella.assets(stage, &mut files).await?;
    }
    let software = super::software::Software::read(plan, &catalog).await?;
    // A profile that omits the Repository chapter keeps the repository
    // facts for Code, without the chapter's pages.
    let repository_area = if let Some(software) = &software &&
        catalog
            .chapters
            .shows(&grapharch_core::chapter::ChapterIri::repository())
    {
        Some(
            super::repository_area::Area::read(plan, &mut catalog, software)
                .await?,
        )
    } else {
        None
    };
    let repository_resources =
        repository::footer(plan, software.as_ref()).await?;
    let title = title(&plan.source, &plan.project).await?;
    let pdf_file = if plan.companion_pdf {
        let placed = PlacedAddress::read(
            &plan.source,
            &PlacedAddress::website_pdf(&plan.target),
        )
        .await?;
        let address = match placed {
            Some(address) => address,
            // As for the Repository chapter: no build placed this target.
            None => {
                let usual = super::companion_pdf::name(
                    &plan.source,
                    &plan.project,
                    &plan.target,
                )
                .await?
                .file_name();
                PlacedAddress::new(usual.clone(), usual)
            },
        };
        catalog.report_move(address.usual(), &address, &plan.target)?;
        Some(address.published().to_owned())
    } else {
        None
    };
    plan.pdf_file = pdf_file.clone();
    plan.pdf_copy = if pdf_file.is_some() {
        PlacedAddress::read(
            &plan.source,
            &PlacedAddress::stable_website_pdf(&plan.target),
        )
        .await?
        .map(|address| address.published().to_owned())
    } else {
        None
    };
    let mut known = plan.quality.clone();
    known.extend(catalog.issues()?);
    let chapter_issues = super::chapter_issues::ChapterIssues::attribute(
        plan,
        &catalog,
        repository_area.is_some(),
        &known,
    );
    let quality = super::quality_chapter::QualityChapter::read(
        plan,
        &catalog,
        repository_area.is_some(),
        &known,
    )
    .await?;
    let mut header = Header {
        chapters: catalog.chapters.clone(),
        pdf_file,
        documentation: catalog.footer_guides(),
        theme_iri,
        repository_resources,
        repository_area,
        title,
        repository: repository::link(plan, theme).await?,
        theme,
        identity,
        links: header_links::Links::read(plan, &sources, &catalog.bases)
            .await?,
        metadata: metadata::Metadata::read(plan).await?,
        navigation: navigation::Navigations::read(plan, &catalog).await?,
        chrome,
        footer: site_chrome::SiteFooter::read(plan, &sources, &catalog.bases)
            .await?,
        favicon: site_chrome::Favicon::read(plan, &catalog.bases).await?,
        tagline: tagline(plan).await?,
        description: if chrome.footer_description() {
            ProjectDescription::read(plan).await?
        } else {
            None
        },
        footer_additions: super::footer_additions::FooterAdditions::read(
            plan, &catalog,
        )
        .await?,
        status_band,
        unofficial_copy,
        decorations: site_chrome::Decorations::read(plan, &sources).await?,
        software,
        umbrella,
        family_menu,
        chapter_issues,
        quality,
        parts: super::page_parts::PageParts::default(),
    };
    header.favicon.assets(stage, &mut files).await?;
    super::page_script::PageScript::of(&header)
        .write(stage, &mut files)
        .await?;
    if header.theme.repository() || header.companion_sidebar_resizable() {
        async_fs_io::write_bytes(
            stage.join("sidebar-resize.js"),
            (include_str!("sidebar-resize.js")).as_ref(),
        )
        .await?;
        files.push("sidebar-resize.js".into());
    }
    header
        .metadata
        .indexes(
            plan,
            stage,
            &catalog,
            header.repository_area.as_ref(),
            &mut files,
        )
        .await?;
    let ontology_downloads =
        super::ontology_downloads::OntologyDownloads::read(plan, &catalog)
            .await?;
    let pages = PageWriter {
        plan,
        stage,
        catalog: &catalog,
        header: &header,
        ontology_downloads: &ontology_downloads,
    };
    let mut diagrams = false;
    let mut entries = Entries::new(plan).await?;
    // bounded: one page's selected fragments, never the complete site's bodies.
    let mut body = super::page_text::PageText::default();
    let mut current = None;
    let mut fragments = Vec::new();
    let mut tab_files = 0;
    let mut seen = HashMap::new();
    while let Some(entry) = entries.next(plan).await? {
        diagrams |= grapharch_render_engine::diagram_notes::contains(
            &entry.body,
            &entry.format,
        );
        let owner = catalog.owner(&entry.fragment)?;
        if current.as_ref().is_some_and(|page| page != &owner) {
            let page = current.take().unwrap();
            pages
                .write(
                    &page,
                    body.as_str(),
                    &fragments,
                    &mut files,
                    &mut tab_files,
                )
                .await?;
            header.parts.write(stage, &mut files).await?;
            body.clear();
            fragments.clear();
        }
        if current.is_none() {
            ensure!(
                seen.insert(owner.clone(), ()).is_none(),
                "website page fragments must occupy contiguous placements"
            );
            current = Some(owner.clone());
        }
        body.push(catalog.page(&owner)?, &entry)?;
        fragments.push(entry.fragment);
    }
    if let Some(page) = current {
        pages
            .write(
                &page,
                body.as_str(),
                &fragments,
                &mut files,
                &mut tab_files,
            )
            .await?;
    }
    if let Some(area) = &header.repository_area {
        area.write(plan, &catalog, &header, stage, &mut files)
            .await?;
    }
    tracing::debug!(
        phase = "website-authored-pages",
        elapsed_ms = started.elapsed().as_millis()
    );
    if diagrams {
        ensure!(
            !catalog.pages.values().any(|page| {
                page.route == grapharch_render_engine::diagram_notes::ROUTE
            }),
            "diagram note route conflicts with a selected asset"
        );
        Report {
            slug:             "diagram-notes",
            title:            "Diagram interpretation",
            body:             grapharch_render_engine::diagram_notes::html()
                .as_bytes(),
            navigation_owner: None,
            breadcrumb_root:  None,
        }
        .write(plan, stage, &catalog, &header)
        .await?;
        files.push(grapharch_render_engine::diagram_notes::ROUTE.into());
    }
    // The search index is written before the report, which lists its issue.
    if header.chrome.search() {
        search::write(plan, &catalog, &header, stage, &mut files).await?;
    }
    let mut assets = Vec::new(); // bounded: as the website's assets.
    pages.write_assets(&mut assets).await?;
    let aliases = Aliases::read(plan, &catalog).await?;
    let external_redirects = ExternalRedirects::read(plan, &catalog).await?;
    let later = OwnLinks::read(plan, &catalog)
        .await?
        .check(
            files
                .iter()
                .chain(&assets)
                .map(String::as_str)
                .chain(plan.pdf_file.as_deref())
                .chain(plan.pdf_copy.as_deref()),
            aliases.routes().chain(external_redirects.routes()),
            stage,
        )
        .await?;
    if let Some(issue) = catalog.recorder.omission(&plan.target)? {
        catalog.issues.report(issue)?;
    }
    // Every issue: those the plan recorded and those found while rendering.
    let mut issues = plan.quality.clone();
    issues.extend(catalog.issues()?);
    let chapter_issues = super::chapter_issues::ChapterIssues::attribute(
        plan,
        &catalog,
        header.repository_area.is_some(),
        &issues,
    );
    chapter_issues
        .write(plan, stage, &catalog, &header, &mut files)
        .await?;
    if header.quality.is_shown() {
        header.quality = super::quality_chapter::QualityChapter::read(
            plan,
            &catalog,
            header.repository_area.is_some(),
            &issues,
        )
        .await?;
        header
            .quality
            .write(
                plan,
                stage,
                &catalog,
                &header,
                (&chapter_issues, &issues),
                &mut files,
            )
            .await?;
    }
    // The complete report. The Quality chapter links it, and the build
    // summary names it, for a reviewer or a CI log.
    if !issues.is_empty() {
        ensure!(
            !files.iter().any(|route| route == "quality-issues.html"),
            "authored page conflicts with the quality report route"
        );
        // bounded: quality evidence is already limited by the publication
        // diagnostic budget.
        let mut body = Vec::new();
        grapharch_render_engine::quality::html_heading(
            &mut body,
            &issues,
            "Quality issues",
            &plan.quality_evidence,
            1,
        )
        .await?;
        Report {
            slug:             "quality-issues",
            title:            "Quality issues",
            body:             &body,
            navigation_owner: None,
            breadcrumb_root:  None,
        }
        .write(plan, stage, &catalog, &header)
        .await?;
        files.push("quality-issues.html".into());
    }
    ensure!(
        !files.iter().any(|route| route == "provenance.html"),
        "authored page conflicts with provenance report route"
    );
    // bounded: provenance has at most 128 repositories and five recent commits
    // each.
    let mut body = Vec::new();
    plan.provenance
        .html_heading(&mut body, "Document provenance", 1)
        .await?;
    Report {
        slug:             "provenance",
        title:            "Document provenance",
        body:             &body,
        navigation_owner: None,
        breadcrumb_root:  None,
    }
    .write(plan, stage, &catalog, &header)
    .await?;
    files.push("provenance.html".into());
    if let Some(body) = catalog.top_pages("./") {
        let route = super::catalog::TOP_PAGES.route();
        ensure!(
            !files.contains(&route),
            "authored page conflicts with the route {route}"
        );
        Report {
            slug:             super::catalog::TOP_PAGES.slug,
            title:            super::catalog::TOP_PAGES.title,
            body:             body.as_bytes(),
            navigation_owner: None,
            breadcrumb_root:  None,
        }
        .write(plan, stage, &catalog, &header)
        .await?;
        files.push(route);
    }
    header.parts.write(stage, &mut files).await?;
    files.append(&mut assets);
    async_fs_io::write_bytes(
        stage.join(grapharch_core::reference::RECORD_FILE),
        (catalog
            .recorder
            .nquads(&grapharch_core::reference::graph(&plan.target))?)
        .as_ref(),
    )
    .await?;
    files.push(grapharch_core::reference::RECORD_FILE.into());
    header.metadata.finish().await?;
    let before_aliases = files.len();
    aliases.write(plan, stage, &catalog, &mut files).await?;
    external_redirects.write(stage, &mut files).await?;
    let cards = files
        .iter()
        .filter(|file| super::social_card::owns(file))
        .count();
    let parts = files
        .iter()
        .filter(|file| super::page_parts::owns(file))
        .count();
    artifacts.validate(
        files.len() - before_aliases + tab_files,
        cards,
        parts,
        ontology_downloads.published(),
        files.len(),
    )?;
    tracing::debug!(
        phase = "website-complete",
        elapsed_ms = started.elapsed().as_millis(),
        files = files.len()
    );
    catalog.later_links = LaterLinks::keep(
        later.into_iter(),
        IssueLedger::new(plan.policy, plan.issue_severities.clone()),
    )
    .await?;
    Ok((files, catalog))
}

/// The profile's `ga:tagline`.
async fn tagline(plan: &Plan) -> Result<Option<String>> {
    match plan.source.optional(&plan.profile, "tagline").await? {
        None => Ok(None),
        Some(oxrdf::Term::Literal(text)) if !text.value().trim().is_empty() => {
            Ok(Some(text.value().to_owned()))
        },
        Some(_) => anyhow::bail!("ga:tagline must be a nonempty literal"),
    }
}
