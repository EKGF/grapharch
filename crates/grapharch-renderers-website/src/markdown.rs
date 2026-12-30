use {
    super::catalog::{Catalog, Page},
    anyhow::{Result, ensure},
    grapharch_core::{
        markdown::heading_ids::HeadingIds,
        reference::{ReferenceClassifier, ReferenceForm},
        unresolved_image::UnresolvedImage,
    },
    pulldown_cmark::{Event, LinkType, Tag, TagEnd},
};

mod heading_ids;
pub(super) use heading_ids::{Heading, headings};

pub(super) struct Content {
    pub html:     String,
    pub headings: Vec<Heading>,
}
pub(super) fn render(
    body: &str,
    page: &Page,
    catalog: &Catalog,
    smart_symbols: bool,
) -> Result<Content> {
    render_content(body, page, catalog, smart_symbols, true)
}
pub(super) fn render_tab(
    body: &str,
    page: &Page,
    catalog: &Catalog,
    smart_symbols: bool,
) -> Result<Content> {
    render_content(body, page, catalog, smart_symbols, false)
}
fn render_content(
    body: &str,
    page: &Page,
    catalog: &Catalog,
    smart_symbols: bool,
    record: bool,
) -> Result<Content> {
    let body = catalog.abbreviations.clean(body)?;
    let body = grapharch_core::footnotes::complete(&body, &body)?;
    let mut events = grapharch_core::mermaid::events(
        grapharch_core::markdown::semantic_events(
            grapharch_core::rustdoc::events(
                &body,
                catalog.rustdoc.enabled(page).then_some(&|written| {
                    catalog.rustdoc.links(written, page, catalog)
                }),
            ),
        ),
        &|asset| catalog.pages.contains_key(asset),
    )?;
    let headings = heading_ids::index(
        &events,
        catalog.heading_rule,
        &mut HeadingIds::default(),
    );
    if smart_symbols {
        super::smart_symbols::SmartSymbols::apply(&mut events);
    }
    let mut heading_index = 0;
    let mut image_presentations = Vec::new(); // bounded: one capped Markdown page.
    let mut unlinked = Vec::new(); // bounded: links of one capped Markdown page.
    for (index, event) in events.iter_mut().enumerate() {
        match event {
            Event::Start(Tag::Heading { id, .. }) => {
                *id = Some(headings[heading_index].anchor.clone().into());
                heading_index += 1;
            },
            Event::Start(Tag::Link { link_type, dest_url, .. }) => {
                if grapharch_core::badge::label(dest_url).is_none() &&
                    grapharch_core::anchor::label(dest_url).is_none() &&
                    grapharch_core::temporal::lexical(dest_url).is_none() &&
                    !grapharch_core::measure::semantic(dest_url) &&
                    grapharch_core::content_blocks::table_reference(dest_url)
                        .is_none()
                {
                    // An identifier between angle brackets names something
                    // without promising a link to it.
                    let record = record &&
                        !(*link_type == LinkType::Autolink &&
                            ReferenceForm::parse(dest_url)
                                .is_identifier());
                    match resolve_link(dest_url, page, catalog, record)? {
                        Some(href) => *dest_url = href.into(),
                        None => unlinked.push(index),
                    }
                }
            },
            Event::Start(Tag::Image { dest_url, title, .. }) => {
                if grapharch_core::icon::Icon::parse_uri(dest_url)?.is_some() {
                    continue;
                }
                match super::remote_images::RemoteImageUse::decide(
                    dest_url, page, catalog,
                )? {
                    super::remote_images::RemoteImageUse::Linked(href) => {
                        let hints =
                            grapharch_core::image_hints::ImageHints::parse(
                                title,
                            )?;
                        *dest_url = href.into();
                        *title = hints.title.unwrap_or_default().into();
                        continue;
                    },
                    super::remote_images::RemoteImageUse::Omitted => {
                        unlinked.push(index);
                        continue;
                    },
                    super::remote_images::RemoteImageUse::Collected => {},
                }
                let hints =
                    grapharch_core::image_hints::ImageHints::parse(title)?;
                let key = (page.id.as_str().into(), dest_url.to_string());
                let Some((_, remote, id)) = catalog.references.get(&key) else {
                    // The page's collector reported why it has no asset.
                    unlinked.push(index);
                    continue;
                };
                if id.is_none() &&
                    url::Url::parse(remote).is_ok_and(|url| {
                        grapharch_core::reference::is_badge(&url)
                    })
                {
                    *dest_url = remote.clone().into();
                    continue;
                }
                let id = id
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("image asset is missing"))?;
                let Some(asset) = catalog.pages.get(id) else {
                    // The image's collector reported the file; this names
                    // the page that shows it.
                    catalog.issues.report(
                        UnresolvedImage::NotPublished.issue(dest_url).at(
                            catalog
                                .reference_lines
                                .place(&page.source, dest_url),
                        ),
                    )?;
                    unlinked.push(index);
                    continue;
                };
                let projection = if hints.interactive_svg {
                    ensure!(
                        catalog.presentations.contains(&key),
                        "interactive SVG marker lacks its collected \
                         presentation hint"
                    );
                    Some(
                        catalog
                            .projections
                            .get(id)
                            .ok_or_else(|| {
                                anyhow::anyhow!(
                                    "interactive SVG projection is missing"
                                )
                            })?
                            .clone(),
                    )
                } else {
                    None
                };
                let path = if let Some(projection) = &projection {
                    super::interactive_svg::path(page, projection)
                } else {
                    format!(
                        "{}{}",
                        "../".repeat(page.route.matches('/').count()),
                        asset.route
                    )
                };
                if hints.page_lead ||
                    projection.is_some() ||
                    hints.color_scheme.is_some() ||
                    hints.viewport.is_some() ||
                    hints.width.is_some() ||
                    hints.height.is_some()
                {
                    image_presentations.push((
                        index,
                        projection,
                        path.clone(),
                        hints.clone(),
                    ));
                }
                *dest_url = path.into();
                // The shared HTML presentation captions a figure.
                *title = if hints.figure {
                    hints.encoded()?.into()
                } else {
                    hints.title.unwrap_or_default().into()
                };
            },
            Event::Html(_) |
            Event::InlineHtml(_) |
            Event::Start(Tag::HtmlBlock) |
            Event::End(TagEnd::HtmlBlock) => {
                // Raw HTML is dropped; its Markdown content remains. The plan
                // already recorded it as a quality issue.
                *event = Event::Text("".into());
            },
            Event::Start(Tag::Table(columns)) => {
                ensure!(
                    columns.len() <= 32,
                    "website table exceeds column budget"
                )
            },
            _ => {},
        }
    }
    let mut lead = None;
    let page_prefix = "../".repeat(page.route.matches('/').count());
    for (index, projection, path, hints) in image_presentations {
        if let Some(diagram) = super::interactive_svg::replace(
            &mut events,
            index,
            projection.as_ref(),
            &path,
            &hints,
            &page_prefix,
        )? {
            ensure!(
                lead.replace(diagram).is_none(),
                "only one page lead diagram is allowed"
            );
        }
    }
    unlink(&mut events, &unlinked);
    if let Some(diagram) = lead {
        let insertion =
            if headings.first().is_some_and(|heading| heading.level == 1) {
                events
                    .iter()
                    .position(|event| {
                        matches!(
                            event,
                            Event::End(TagEnd::Heading(
                                pulldown_cmark::HeadingLevel::H1
                            ))
                        )
                    })
                    .expect("an indexed page title has a closing heading tag") +
                    1
            } else {
                0
            };
        events.insert(insertion, diagram);
    }
    let events = grapharch_renderers_class_diagram::resolve(events, |iri| {
        resolve_link(iri, page, catalog, record)?
            .map(Some)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "{}: unresolved diagram link {iri}",
                    page.source
                )
            })
    })?;
    let mut html = String::new();
    pulldown_cmark::html::push_html(
        &mut html,
        catalog
            .abbreviations
            .html(
                catalog
                    .conformance
                    .html(grapharch_render_engine::markdown_html::events(
                        events.into_iter(),
                    )?)
                    .into_iter(),
            )?
            .into_iter(),
    );
    html = html.replace(
        "href=\"#grapharch-diagram-note\"",
        &format!(
            "href=\"{}{}#{}\"",
            "../".repeat(page.route.matches('/').count()),
            grapharch_render_engine::diagram_notes::ROUTE,
            grapharch_render_engine::diagram_notes::ID
        ),
    );
    Ok(Content { html: super::card_links::authored(html), headings })
}
/// Render broken links as their text: drop each listed link start and its
/// matching end. Indices are positions of `Event::Start(Tag::Link)`.
fn unlink(events: &mut Vec<Event<'_>>, starts: &[usize]) {
    if starts.is_empty() {
        return;
    }
    let mut remove = vec![false; events.len()]; // bounded: one page's events.
    for &start in starts {
        remove[start] = true;
        let mut depth = 0usize;
        for (offset, event) in events[start + 1..].iter().enumerate() {
            match event {
                Event::Start(Tag::Link { .. } | Tag::Image { .. }) => {
                    depth += 1;
                },
                Event::End(TagEnd::Link | TagEnd::Image) if depth == 0 => {
                    remove[start + 1 + offset] = true;
                    break;
                },
                Event::End(TagEnd::Link | TagEnd::Image) => depth -= 1,
                _ => {},
            }
        }
    }
    let mut index = 0;
    events.retain(|_| {
        index += 1;
        !remove[index - 1]
    });
}

/// The href of one reference, decided by the reference classifier; `None`
/// for a broken reference, which is reported as a quality issue.
pub(super) fn link(
    value: &str,
    page: &Page,
    catalog: &Catalog,
) -> Result<Option<String>> {
    resolve_link(value, page, catalog, true)
}
fn resolve_link(
    value: &str,
    page: &Page,
    catalog: &Catalog,
    record: bool,
) -> Result<Option<String>> {
    // Recorded references were decided before rendering; only references
    // generated from the graph itself (diagram and SVG IRIs) decide here.
    let classification =
        match catalog
            .decisions
            .get(&(page.source.clone(), value.to_owned()))
        {
            Some(decided)
                if catalog
                    .pages
                    .get(page.id.as_str())
                    .is_some_and(|original| original.route == page.route) =>
            {
                decided.clone()
            },
            _ => {
                let lookup =
                    super::reference_lookup::PageLookup { page, catalog };
                let classification = ReferenceClassifier::new(&lookup)
                    .classify(value, &page.source, &page.route, false)?;
                if record &&
                    let Some(issue) = classification.issue(
                        value,
                        catalog.reference_lines.place(&page.source, value),
                    )
                {
                    catalog.issues.report_link(issue, value)?;
                }
                classification
            },
        };
    if record {
        catalog.record_reference(page, value, &classification)?;
    }
    Ok(classification.href)
}
