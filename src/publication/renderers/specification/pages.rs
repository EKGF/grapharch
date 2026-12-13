//! Component-sized specifications, with one bounded routing/search index shared
//! by every page. All content and hierarchy come from the pinned plan.
use {
    super::{
        native,
        outline::{Outline, Toc, markdown_html},
    },
    crate::publication::{
        core::{
            diagnostics::{Diagnostic, Severity},
            native_html::{self, Links},
        },
        renderers::engine::{
            appendix::code_language,
            content::{Entries, Entry},
            identity::metadata,
            markup::{Markdown, html_escape, structural_heading},
            model::Plan,
            page_route::{PageRoute, PageSlug},
        },
    },
    anyhow::{Context, Result, ensure},
    async_fs_io::AsyncFile as File,
    serde::Serialize,
    std::{
        collections::{HashMap, hash_map},
        path::Path,
    },
    tokio::io::{AsyncWriteExt, BufWriter},
};

#[derive(Serialize)]
pub(in crate::publication::renderers) struct SearchEntry {
    pub(in crate::publication::renderers) title:      String,
    pub(in crate::publication::renderers) href:       String,
    pub(in crate::publication::renderers) kind:       String,
    pub(in crate::publication::renderers) context:    String,
    pub(in crate::publication::renderers) identifier: String,
}
pub(in crate::publication::renderers) struct Page {
    pub(in crate::publication::renderers) title:    String,
    pub(in crate::publication::renderers) route:    PageRoute,
    pub(in crate::publication::renderers) kind:     String,
    pub(in crate::publication::renderers) parent:   Option<usize>,
    /// The subjects the page's first entry documents.
    pub(in crate::publication::renderers) subjects: Vec<oxrdf::NamedNode>,
    toc:                                            Toc,
    contents:                                       String,
}
pub(in crate::publication::renderers) struct Catalog {
    pub(in crate::publication::renderers) pages:      Vec<Page>,
    pub(in crate::publication::renderers) owners:     HashMap<String, usize>,
    pub(in crate::publication::renderers) placements: HashMap<String, usize>,
    pub(in crate::publication::renderers) search:     Vec<SearchEntry>,
}

impl Catalog {
    fn anchor(&mut self, id: String, page: usize) -> Result<()> {
        ensure!(
            ![
                "document",
                "toc",
                "toc-title",
                "toc-resizer",
                "spec-search",
                "spec-search-title",
                "spec-search-query",
                "spec-search-kind",
                "spec-search-status",
                "spec-search-results"
            ]
            .contains(&id.as_str()),
            "publication anchor conflicts with navigation: {id}"
        );
        ensure!(
            self.owners.len() <
                crate::publication::core::family_limits::SPECIFICATION_ANCHORS,
            "specification anchor budget exceeded"
        );
        ensure!(
            self.owners.insert(id.clone(), page).is_none(),
            "duplicate publication anchor {id}"
        );
        Ok(())
    }

    fn href(&self, id: &str, current: usize) -> Result<String> {
        let page = *self.owners.get(id).ok_or_else(|| {
            anyhow::anyhow!("unresolved publication reference #{id}")
        })?;
        Ok(if page == current {
            format!("#{id}")
        } else {
            format!(
                "{}#{id}",
                self.pages[page].route.href_from(&self.pages[current].route)
            )
        })
    }
}

/// The page slugs claimed so far, with the page that claimed each one.
#[derive(Default)]
struct Slugs(HashMap<PageSlug, String>);

impl Slugs {
    /// Claim the route of a new page: its placement's explicit
    /// `ga:pageSlug`, otherwise its title. Explicit slugs are never
    /// normalized; invalid values and collisions are errors.
    async fn claim(
        &mut self,
        entry: &Entry,
        plan: &Plan,
    ) -> Result<(PageRoute, Vec<oxrdf::NamedNode>)> {
        let subjects = subjects(entry, plan).await?;
        let owner = match subjects.as_slice() {
            [subject] => format!("{} <{}>", entry.title, subject.as_str()),
            _ => format!("{} <{}>", entry.title, entry.placement.as_str()),
        };
        let slug =
            match plan.source.optional(&entry.placement, "pageSlug").await? {
                Some(oxrdf::Term::Literal(slug)) => {
                    PageSlug::try_new(slug.value()).with_context(|| {
                        format!(
                            "ga:pageSlug of the page for {owner} is invalid"
                        )
                    })?
                },
                None => {
                    PageSlug::from_title(&entry.title).with_context(|| {
                        format!("the page for {owner} needs a ga:pageSlug")
                    })?
                },
                Some(_) => {
                    anyhow::bail!(
                        "ga:pageSlug of the page for {owner} must be a literal"
                    )
                },
            };
        match self.0.entry(slug) {
            hash_map::Entry::Occupied(claimed) => {
                anyhow::bail!(
                    "page route {}/ of {owner} collides with {}; declare a \
                     distinct ga:pageSlug",
                    claimed.key(),
                    claimed.get()
                )
            },
            hash_map::Entry::Vacant(vacant) => {
                let route = PageRoute::Page(vacant.key().clone());
                vacant.insert(owner);
                Ok((route, subjects))
            },
        }
    }
}
fn local_outline(home: bool, w3c: bool) -> Outline {
    if home {
        Outline::document(w3c)
    } else {
        Outline::page()
    }
}
pub(super) async fn body(
    entry: &Entry,
    plan: &Plan,
    outline: &mut Outline,
) -> Result<String> {
    let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
    if entry.format == "text/html" {
        Ok(native_html::read(
            &entry.body,
            Links::Publication(&plan.targets),
            &mut |depth| outline.heading_number(depth),
        )?
        .html)
    } else if entry.format == "text/markdown" {
        let markdown =
            Markdown::parse(&entry.body, plan, &anchor, &entry.fragment, 1)
                .await?;
        markdown_html(&markdown, outline)
    } else {
        crate::publication::renderers::engine::code::html(
            &entry.body,
            code_language(&entry.format)?,
        )
    }
}
pub(in crate::publication::renderers) async fn catalog(
    plan: &Plan,
) -> Result<Catalog> {
    let mut catalog = Catalog {
        pages:      vec![Page {
            title:    plan.title.clone(),
            route:    PageRoute::Home,
            kind:     "section".into(),
            parent:   None,
            subjects: Vec::new(),
            toc:      Toc::new(),
            contents: String::new(),
        }],
        owners:     HashMap::new(),
        placements: HashMap::new(),
        search:     Vec::new(),
    };
    let toc_depth = plan.toc_depth().await?.unwrap_or(usize::MAX);
    let mut diagrams = false;
    let mut entries = Entries::new(plan).await?;
    let mut page = 0;
    let mut first_section = false;
    let w3c = plan.profile_flag("w3cFrontMatter").await?;
    let mut outline = Outline::document(w3c);
    let mut slugs = Slugs::default();
    while let Some(entry) = entries.next(plan).await? {
        diagrams |=
            crate::publication::renderers::engine::diagram_notes::contains(
                &entry.body,
                &entry.format,
            );
        if entry.first {
            if !matches!(entry.kind.as_str(), "abstract" | "status") {
                if first_section {
                    ensure!(
                        catalog.pages.len() <
                            crate::publication::core::family_limits::SPECIFICATION_PAGES,
                        "specification page budget exceeded"
                    );
                    page = catalog.pages.len();
                    let kind = kind(&entry, plan).await?;
                    let (route, subjects) = slugs.claim(&entry, plan).await?;
                    catalog.pages.push(Page {
                        title: entry.title.clone(),
                        route,
                        subjects,
                        kind: kind.into(),
                        parent: match plan
                            .source
                            .optional(&entry.placement, "parentPlacement")
                            .await?
                        {
                            Some(oxrdf::Term::NamedNode(parent)) => {
                                Some(
                                    *catalog
                                        .placements
                                        .get(parent.as_str())
                                        .ok_or_else(|| {
                                            anyhow::anyhow!(
                                                "page parent must precede \
                                                 child"
                                            )
                                        })?,
                                )
                            },
                            None => None,
                            _ => anyhow::bail!("page parent must be an IRI"),
                        },
                        toc: Toc::new(),
                        contents: String::new(),
                    });
                    outline = local_outline(false, w3c);
                } else {
                    first_section = true;
                }
            }
            catalog
                .placements
                .insert(entry.placement.as_str().into(), page);
            let id = plan.anchor(&entry.placement, None);
            catalog.anchor(id.clone(), page)?;
            let label = outline.component(&entry.kind, &entry.title, 1)?;
            let p = &mut catalog.pages[page];
            p.contents.push_str(&p.toc.entry(1, &id, &label)?);
            catalog.search.push(SearchEntry {
                title:      entry.title.clone(),
                href:       format!(
                    "{}#{id}",
                    catalog.pages[page].route.path()
                ),
                kind:       catalog.pages[page].kind.clone(),
                context:    plan.title.clone(),
                identifier: subjects(&entry, plan)
                    .await?
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            });
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        catalog.anchor(anchor, page)?;
        for id in native::aliases(&entry, plan).await? {
            catalog.anchor(id, page)?;
        }
        // Parse only one capped fragment at a time; retain titles/routes, never
        // bodies.
        let rendered = body(&entry, plan, &mut outline).await?;
        let doc = scraper::Html::parse_fragment(&rendered);
        let selector = scraper::Selector::parse("[id]").unwrap();
        for element in doc.select(&selector) {
            catalog.anchor(element.value().attr("id").unwrap().into(), page)?;
        }
        let headings = scraper::Selector::parse("h1,h2,h3,h4,h5,h6").unwrap();
        for h in doc.select(&headings) {
            let Some(id) = h.value().attr("id") else {
                continue
            };
            let depth = h
                .value()
                .attr("aria-level")
                .unwrap_or(&h.value().name()[1..])
                .parse::<usize>()? -
                1;
            let title = h
                .text()
                .collect::<String>()
                .trim_end_matches('§')
                .trim()
                .to_owned();
            let p = &mut catalog.pages[page];
            if depth <= toc_depth {
                p.contents.push_str(&p.toc.entry(depth, id, &title)?);
            }
            catalog.search.push(SearchEntry {
                title,
                href: format!("{}#{id}", p.route.path()),
                kind: "section".into(),
                context: p.title.clone(),
                identifier: String::new(),
            });
        }
    }
    ensure!(
        first_section,
        "paginated specification requires at least one section"
    );
    if diagrams {
        catalog.anchor(
            crate::publication::renderers::engine::diagram_notes::ID.into(),
            catalog.pages.len() - 1,
        )?;
    }
    catalog.anchor(
        crate::publication::renderers::engine::provenance::ID.into(),
        0,
    )?;
    let provenance_title =
        crate::publication::renderers::engine::appendix::provenance_appendix_title(plan).await?;
    let home = &mut catalog.pages[0];
    home.contents.push_str(&home.toc.entry(
        1,
        crate::publication::renderers::engine::provenance::ID,
        &provenance_title,
    )?);
    catalog.search.push(SearchEntry {
        title:      "Document provenance".into(),
        href:       format!(
            "index.html#{}",
            crate::publication::renderers::engine::provenance::ID
        ),
        kind:       "appendix".into(),
        context:    plan.title.clone(),
        identifier: String::new(),
    });
    for p in &mut catalog.pages {
        p.contents.push_str(&p.toc.finish());
    }
    Ok(catalog)
}

pub(in crate::publication::renderers) async fn write(
    plan: &Plan,
    stage: &Path,
) -> Result<(Vec<String>, Vec<Diagnostic>)> {
    let catalog = catalog(plan).await?;
    write_catalog(plan, stage, &catalog, None).await
}

pub(in crate::publication::renderers) fn book_contents(
    catalog: &Catalog,
    members: &[usize],
) -> Result<String> {
    // Book members are never the home page, so every member page shares one
    // directory depth and therefore one valid set of relative links.
    let from = members
        .first()
        .map(|i| &catalog.pages[*i].route)
        .ok_or_else(|| anyhow::anyhow!("book has no member pages"))?;
    ensure!(
        members
            .iter()
            .all(|i| catalog.pages[*i].route.root() == from.root()),
        "book member pages must share one directory depth"
    );
    let mut html = String::from("<ol>");
    let has_ontology =
        members.iter().any(|i| catalog.pages[*i].kind != "module");
    for page in members
        .iter()
        .map(|i| &catalog.pages[*i])
        .filter(|p| !has_ontology || p.kind != "module")
    {
        let entries = page
            .contents
            .strip_prefix("<ol>")
            .and_then(|s| s.strip_suffix("</ol>"))
            .ok_or_else(|| {
                anyhow::anyhow!("invalid specification TOC structure")
            })?;
        html.push_str(&entries.replace(
            "href=\"#",
            &format!(
                "href=\"{}#",
                html_escape(&page.route.href_from(from))
            ),
        ));
        ensure!(
            html.len() <=
                crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
            "book table of contents exceeds byte budget"
        );
    }
    html.push_str("</ol>");
    Ok(html)
}

pub(in crate::publication::renderers) struct BookContext {
    pub title:    String,
    pub route:    PageRoute,
    pub pdf:      Option<String>,
    pub contents: std::sync::Arc<String>,
    pub search:   String,
}
pub(in crate::publication::renderers) async fn write_catalog(
    plan: &Plan,
    stage: &Path,
    catalog: &Catalog,
    books: Option<&HashMap<usize, BookContext>>,
) -> Result<(Vec<String>, Vec<Diagnostic>)> {
    let header = metadata::header(plan).await?;
    let library = if books.is_none() {
        super::library::Home::read(plan, catalog).await?
    } else {
        None
    };
    let mut files = vec![
        "style.css".into(),
        "search-index.json".into(),
        "navigation.json".into(),
    ];
    let search = serde_json::to_vec(&catalog.search)?;
    ensure!(
        search.len() <=
            crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
        "specification search index byte budget exceeded"
    );
    async_fs_io::write_bytes(
        stage.join("search-index.json"),
        (search).as_ref(),
    )
    .await?;
    let navigation: Vec<_> = catalog
        .pages
        .iter()
        .map(|p| {
            Navigation {
                title:  &p.title,
                href:   p.route.path(),
                parent: p.parent,
            }
        })
        .collect();
    async_fs_io::write_bytes(
        stage.join("navigation.json"),
        (serde_json::to_vec(&navigation)?).as_ref(),
    )
    .await?;
    let terminology = crate::publication::core::collection::Terminology::read(
        &plan.source,
        &plan.profile,
    )
    .await?;
    let overview_title = html_escape(&terminology.overview());
    let mut entries = Entries::new(plan).await?;
    let mut current = None;
    let mut section_open = false;
    let mut file: Option<BufWriter<File>> = None;
    let w3c = plan.profile_flag("w3cFrontMatter").await?;
    let mut outline = Outline::document(w3c);
    let mut diagnostics = plan.quality.clone();
    let mut root = "";
    while let Some(entry) = entries.next(plan).await? {
        let page = catalog.placements[entry.placement.as_str()];
        if books.is_some() && page == 0 {
            continue;
        }
        if current != Some(page) {
            if let Some(mut previous) = file.take() {
                if section_open {
                    previous.write_all(b"</section>").await?;
                }
                end(
                    &mut previous,
                    plan,
                    current == Some(0),
                    current ==
                        catalog
                            .owners
                            .get(crate::publication::renderers::engine::diagram_notes::ID)
                            .copied(),
                    root,
                )
                .await?;
            }
            let p = &catalog.pages[page];
            root = p.route.root();
            let path = p.route.path();
            if let Some(directory) = stage.join(&path).parent() {
                async_fs_io::ensure_dir(directory).await?;
            }
            let mut next =
                BufWriter::new(File::create(stage.join(&path)).await?);
            files.push(path);
            let context = books.and_then(|books| books.get(&page));
            let book_breadcrumb = context
                .filter(|b| b.route != p.route)
                .map(|b| {
                    format!(
                        "<a href=\"{}\">{}</a> / ",
                        html_escape(&b.route.href_from(&p.route)),
                        html_escape(&b.title)
                    )
                })
                .unwrap_or_default();
            let search_index = format!(
                "{root}{}",
                context
                    .map(|b| b.search.as_str())
                    .unwrap_or("search-index.json")
            );
            let mut header_html = page_header(
                &header.html,
                &p.title,
                context.and_then(|b| b.pdf.as_deref()),
            )?;
            if library.is_some() {
                header_html = super::library::home_badge(
                    &header_html,
                    &terminology.overview(),
                )?;
            }
            if context.is_some_and(|book| book.pdf.is_none()) {
                header_html.push_str(
                    "<aside class=\"markdown-alert markdown-alert-caution\" \
                     role=\"alert\"><p>PDF generation failed. The HTML book \
                     is available. See the <a \
                     href=\"index.html#publication-diagnostics\">publication \
                     diagnostics</a>.</p></aside>",
                );
            }
            let toc_title = if context.is_some() {
                "Table of Contents"
            } else {
                "On this page"
            };
            let contents = context
                .map(|book| book.contents.as_str())
                .unwrap_or(&p.contents);
            let home = page == 0 && library.is_some();
            if home {
                let home = library.as_ref().unwrap();
                header_html = header_html.replacen(
                    "</h1>",
                    &format!(
                        "</h1><div class=\"library-introduction\">{}</div>",
                        home.introduction
                    ),
                    1,
                );
                if !home.status.is_empty() {
                    header_html.push_str(&format!(
                        "<details class=\"library-publication-details\"\
                         ><summary>Status of this \
                         document</summary>{}</details>",
                        home.status
                    ));
                }
            }

            // Every root-relative reference of the shared header, such as a
            // product logo or a book PDF, is rebased onto this page.
            header_html = p.route.rebase_html(&header_html)?;
            let body_class = if home { " library-home" } else { "" };
            let bookshelf_link = if context.is_some() {
                format!(
                    "<p><a href=\"{root}index.html\">Back to bookshelf</a></p>"
                )
            } else if page != 0 {
                format!(
                    "<p class=\"library-home-link\"><a \
                     href=\"{root}index.html\">← {overview_title}</a></p>"
                )
            } else {
                String::new()
            };
            let site_bar = plan
                .site_bar
                .as_ref()
                .map(|bar| bar.html(root))
                .unwrap_or_default();
            let sidebar_contents = if home {
                include_str!("navigation.html").to_owned()
            } else {
                format!("{}{contents}", include_str!("navigation.html"))
            };
            next.write_all(
                format!(
                    "<!doctype html><html lang=\"en\"><head><meta \
                     charset=\"utf-8\"><meta name=\"viewport\" \
                     content=\"width=device-width,initial-scale=1\"><meta \
                     name=\"grapharch-revision\" content=\"{}\"><title>{} · \
                     {}</title><link rel=\"stylesheet\" \
                     href=\"{root}style.css\"><link rel=\"icon\" \
                     href=\"data:,\"></head><body class=\"specification \
                     specification-pages{body_class}\" \
                     style=\"--authority-color:{}\"><a class=\"skip-link\" \
                     href=\"#document\">Skip to document</a>{site_bar}<main \
                     id=\"document\"><p class=\"family-breadcrumb\"><a \
                     href=\"{root}index.html\">{}</a> / \
                     {book_breadcrumb}{}</p>{header_html}<nav id=\"toc\" \
                     class=\"toc\" role=\"doc-toc\" \
                     aria-labelledby=\"toc-title\" \
                     data-search-index=\"{search_index}\"><h2 \
                     id=\"toc-title\">{toc_title}</\
                     h2>{bookshelf_link}{sidebar_contents}</nav>",
                    html_escape(plan.revision.as_str()),
                    html_escape(&p.title),
                    html_escape(&plan.title),
                    header.color,
                    html_escape(&plan.title),
                    html_escape(&p.title)
                )
                .as_bytes(),
            )
            .await?;
            file = Some(next);
            section_open = false;
            current = Some(page);
            outline = local_outline(page == 0, w3c);
        }
        if library.is_some() &&
            page == 0 &&
            matches!(entry.kind.as_str(), "abstract" | "status")
        {
            if entry.first {
                outline.component(&entry.kind, &entry.title, 1)?;
            }
            continue;
        }
        let file = file.as_mut().unwrap();
        if entry.first {
            if section_open {
                file.write_all(b"</section>").await?;
            }
            section_open = true;
            let id = plan.anchor(&entry.placement, None);
            let label = outline.component(&entry.kind, &entry.title, 1)?;
            file.write_all(
                format!(
                    "<section id=\"{id}\" data-page-body=\"{}\">{}",
                    html_escape(&entry.title),
                    structural_heading(2, &label, &id)
                )
                .as_bytes(),
            )
            .await?;
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        for id in native::aliases(&entry, plan).await? {
            file.write_all(
                format!("<span id=\"{}\"></span>", html_escape(&id)).as_bytes(),
            )
            .await?;
        }
        let rendered = body(&entry, plan, &mut outline).await?;
        let (mut routed, errors) = route_links(&rendered, catalog, page)?;
        if let Some(home) = &library &&
            entry.fragment.as_str() == home.fragment
        {
            routed = home.render(&routed);
        }
        for (reference, message) in errors {
            let issue = plan.admit(
                Diagnostic::new(
                    Severity::Error,
                    "unresolved-native-reference",
                    message,
                    reference,
                )
                .in_fragment(entry.fragment.as_str())
                .suggest(
                    "Link to a heading or anchor that a selected fragment \
                     defines, or select the fragment that defines it",
                ),
            )?;
            ensure!(
                diagnostics.len() < 1024,
                "diagnostic budget exceeded"
            );
            file.write_all(
                format!(
                    "<aside class=\"markdown-alert markdown-alert-caution\" \
                     role=\"alert\"><p \
                     class=\"markdown-alert-title\">Publication \
                     diagnostic</p><p>{}</p></aside>",
                    html_escape(&issue.message)
                )
                .as_bytes(),
            )
            .await?;
            diagnostics.push(issue);
        }
        file.write_all(
            format!(
                "<div class=\"fragment\" id=\"{anchor}\" data-fragment=\"{}\" \
                 data-format=\"{}\">{routed}</div>",
                html_escape(entry.fragment.as_str()),
                html_escape(&entry.format)
            )
            .as_bytes(),
        )
        .await?;
    }
    if let Some(mut file) = file {
        if section_open {
            file.write_all(b"</section>").await?;
        }
        end(
            &mut file,
            plan,
            current == Some(0),
            current ==
                catalog.owners.get(crate::publication::renderers::engine::diagram_notes::ID).copied(),
            root,
        )
        .await?;
    }
    Ok((files, diagnostics))
}
async fn end(
    file: &mut BufWriter<File>,
    plan: &Plan,
    home: bool,
    diagrams: bool,
    root: &str,
) -> Result<()> {
    if home && !plan.quality.is_empty() {
        let title =
            crate::publication::renderers::engine::appendix::quality_appendix_title(plan).await?;
        crate::publication::renderers::engine::quality::html_titled(
            file,
            &plan.quality,
            &title,
            &plan.quality_evidence,
        )
        .await?;
    } else if !plan.quality.is_empty() {
        file.write_all(
            format!(
                "<p><a href=\"{root}index.html#quality-issues\">Quality \
                 issues</a></p>"
            )
            .as_bytes(),
        )
        .await?;
    }
    if home {
        plan.provenance
            .html(
                file,
                &crate::publication::renderers::engine::appendix::provenance_appendix_title(plan)
                    .await?,
            )
            .await?;
    } else {
        file.write_all(
            format!(
                "<p><a href=\"{root}index.html#document-provenance\">Document \
                 provenance</a></p>"
            )
            .as_bytes(),
        )
        .await?;
    }
    crate::publication::renderers::engine::diagram_notes::append_html(
        file, diagrams,
    )
    .await?;
    file.write_all(
        format!(
            "<footer>{}</footer></main>",
            crate::publication::renderers::engine::credit::html()
        )
        .as_bytes(),
    )
    .await?;
    file.write_all(include_str!("search.html").as_bytes())
        .await?;
    file.write_all(b"<div id=\"toc-resizer\" class=\"toc-resizer\" role=\"separator\" aria-label=\"Resize table of contents\" aria-controls=\"toc\" aria-orientation=\"vertical\" tabindex=\"0\" hidden></div><script>").await?;
    file.write_all(include_str!("sidebar.js").as_bytes())
        .await?;
    file.write_all(b"</script></body></html>").await?;
    file.flush().await?;
    Ok(())
}

pub(in crate::publication::renderers) fn page_header(
    header: &str,
    title: &str,
    pdf: Option<&str>,
) -> Result<String> {
    let mut document = scraper::Html::parse_fragment(header);
    let title_id = document
        .select(&scraper::Selector::parse("h1").unwrap())
        .next()
        .and_then(|h| h.first_child())
        .map(|n| n.id())
        .ok_or_else(|| anyhow::anyhow!("missing publication title"))?;
    let pdf_id = document
        .select(&scraper::Selector::parse("a.pdf-download").unwrap())
        .next()
        .map(|a| a.id());
    let mut node = document.tree.get_mut(title_id).unwrap();
    let scraper::Node::Text(text) = node.value() else {
        anyhow::bail!("publication title must be text")
    };
    text.text = title.into();
    if let Some(pdf) = pdf &&
        pdf_id.is_none()
    {
        // A book has its own PDF even where the publication has none.
        return Ok(format!(
            "{}{}",
            document.root_element().inner_html(),
            crate::publication::renderers::engine::pdf_download::link(
                pdf,
                "Book PDF",
                "pdf-download"
            )
        ));
    }
    if let Some(pdf) = pdf {
        let pdf_id = pdf_id.expect("checked above");
        let mut node = document.tree.get_mut(pdf_id).unwrap();
        let scraper::Node::Element(element) = node.value() else {
            unreachable!()
        };
        for (name, value) in element.attrs.iter_mut() {
            if &*name.local == "href" {
                *value = pdf.into();
            }
        }
    } else if let Some(pdf_id) = pdf_id {
        document.tree.get_mut(pdf_id).unwrap().detach();
    }
    Ok(document.root_element().inner_html())
}

pub(super) async fn kind(entry: &Entry, plan: &Plan) -> Result<&'static str> {
    let subjects = subjects(entry, plan).await?;
    // A component documenting several subjects is a general section, rather
    // than an individual ontology/module page.
    if subjects.len() != 1 {
        return Ok("section");
    }
    let subject = &subjects[0];
    let mut types = plan
        .source
        .objects_by(
            subject,
            &oxrdf::NamedNode::new_unchecked(
                crate::publication::core::namespace::RDF_TYPE,
            ),
        )
        .await?;
    let mut ontology = false;
    let mut module = false;
    let mut count = 0;
    while let Some(row) = types.next().await? {
        count += 1;
        ensure!(
            count <= 1024,
            "page subject exceeds type assertion budget"
        );
        ontology |= row["value"] ==
            oxrdf::Term::NamedNode(oxrdf::NamedNode::new_unchecked(
                "http://www.w3.org/2002/07/owl#Ontology",
            ));
        module |= row["value"] ==
            oxrdf::Term::NamedNode(
                crate::publication::core::namespace::term("OntologyModule"),
            );
    }
    Ok(if ontology {
        "ontology"
    } else if module {
        "module"
    } else {
        "section"
    })
}

#[derive(Serialize)]
struct Navigation<'a> {
    title:  &'a str,
    href:   String,
    parent: Option<usize>,
}

pub(super) async fn subjects(
    entry: &Entry,
    plan: &Plan,
) -> Result<Vec<oxrdf::NamedNode>> {
    let mut rows = plan.source.objects(&entry.fragment, "subject").await?;
    let mut subjects = Vec::new();
    while let Some(row) = rows.next().await? {
        ensure!(
            subjects.len() < 1024,
            "fragment exceeds subject navigation budget"
        );
        let oxrdf::Term::NamedNode(subject) = &row["value"] else {
            anyhow::bail!("fragment subject must be an IRI")
        };
        subjects.push(subject.clone());
    }
    ensure!(
        !subjects.is_empty(),
        "fragment has no documentable subject"
    );
    subjects.sort();
    Ok(subjects)
}

pub(super) fn route_links(
    html: &str,
    catalog: &Catalog,
    current: usize,
) -> Result<(String, Vec<(String, String)>)> {
    // Parse one capped fragment. Mutate only actual HTML URL attributes;
    // quoted source examples and code text must never be interpreted as links.
    // Anchor links go to the page that owns the anchor; every other
    // root-relative reference is rebased onto the current page.
    let route = &catalog.pages[current].route;
    let mut document = scraper::Html::parse_fragment(html);
    let selector = scraper::Selector::parse("[href],[src]").unwrap();
    let nodes: Vec<_> = document.select(&selector).map(|a| a.id()).collect(); // bounded: one capped fragment.
    let mut errors = Vec::new();
    for id in nodes {
        let mut node = document.tree.get_mut(id).unwrap();
        let scraper::Node::Element(element) = node.value() else {
            unreachable!()
        };
        let link = &*element.name.local == "a";
        for (name, value) in element.attrs.iter_mut() {
            if !matches!(&*name.local, "href" | "src") {
                continue;
            }
            let Some(anchor) = value.strip_prefix('#') else {
                if let Some(rebased) = route.rebase(value)? {
                    *value = rebased.into();
                }
                continue;
            };
            if !link || &*name.local != "href" {
                continue;
            }
            match catalog.href(anchor, current) {
                Ok(href) => *value = href.into(),
                Err(error) => {
                    ensure!(
                        errors.len() < 1024,
                        "fragment diagnostic budget exceeded"
                    );
                    errors.push((value.to_string(), error.to_string()));
                },
            }
        }
    }
    Ok((document.root_element().inner_html(), errors))
}
