use {
    super::model::Plan,
    anyhow::{Result, bail, ensure},
    pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd},
    std::collections::{HashMap, HashSet},
};

pub(super) struct Markdown<'a> {
    // bounded: one fragment, capped at 1 MiB before parsing; never the corpus.
    pub abbreviations:   std::sync::Arc<super::abbreviations::Abbreviations>,
    pub events:          Vec<Event<'a>>,
    pub conformance:     super::normative::Conformance,
    base_level:          usize,
    heading_depth:       usize,
    pub component_depth: usize,
}

impl<'a> Markdown<'a> {
    pub async fn parse(
        body: &'a str,
        plan: &Plan,
        prefix: &str,
        fragment: &oxrdf::NamedNode,
        component_depth: usize,
    ) -> Result<Self> {
        Self::parse_with_site(
            body,
            plan,
            prefix,
            fragment,
            component_depth,
            None,
        )
        .await
    }

    pub(super) async fn parse_with_site(
        body: &'a str,
        plan: &Plan,
        prefix: &str,
        fragment: &oxrdf::NamedNode,
        component_depth: usize,
        site: Option<&super::website::Catalog>,
    ) -> Result<Self> {
        ensure!(
            body.len() <= 1024 * 1024,
            "fragment exceeds Markdown rendering limit"
        );
        let options = crate::publication::markdown::options();
        // bounded: maps and events refer only to this capped fragment.
        let body = plan.abbreviations.clean(body)?;
        let contextual =
            super::content_blocks::enclosing(plan, fragment, fragment, &body)
                .await?;
        let contextual =
            crate::publication::footnotes::complete(&contextual, &contextual)?;
        let mut events = crate::publication::mermaid::events(
            crate::publication::markdown::semantic_events(match site {
                Some(site) => site.markdown_events(&contextual, fragment)?,
                None => {
                    Parser::new_ext(&contextual, options)
                        .map(Event::into_static)
                        .collect()
                },
            }),
            &|asset| plan.images.link(fragment, asset).is_some(),
        )?;
        for event in &mut events {
            if let Event::FootnoteReference(label) |
            Event::Start(Tag::FootnoteDefinition(label)) = event
            {
                *label = format!("{prefix}-fn-{label}").into();
            }
        }
        let base_level = events
            .iter()
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::Heading { level, .. }) => {
                        Some(*level as usize)
                    },
                    _ => None,
                }
            })
            .min()
            .unwrap_or(1);
        let heading_depth =
            match plan.source.optional(fragment, "headingDepth").await? {
                None => 1,
                Some(oxrdf::Term::Literal(value)) => {
                    ensure!(
                        value.datatype().as_str() ==
                            "http://www.w3.org/2001/XMLSchema#integer",
                        "fragment headingDepth must have datatype xsd:integer"
                    );
                    value.value().parse::<usize>()?
                },
                Some(_) => bail!("fragment headingDepth must be an integer"),
            };
        ensure!(
            (1..=4).contains(&heading_depth),
            "fragment headingDepth must be between 1 and 4"
        );
        plan.heading_policy
            .apply(fragment, base_level, &mut events)?;
        let raw_html = |event: &Event<'_>| {
            matches!(
                event,
                Event::Html(_) |
                    Event::InlineHtml(_) |
                    Event::Start(Tag::HtmlBlock) |
                    Event::End(TagEnd::HtmlBlock)
            )
        };
        if events.iter().any(raw_html) {
            // A lenient build omits raw HTML the shared output cannot
            // represent, with a warning; a strict build fails.
            ensure!(
                crate::publication::reference::LinkPolicy::read(
                    &plan.source,
                    &plan.project
                )
                .await? ==
                    crate::publication::reference::LinkPolicy::Lenient,
                "raw HTML is not supported in shared Markdown"
            );
            eprintln!(
                "warning: unsupported-raw-html: {fragment}: raw HTML is \
                 omitted from the shared {} output, such as its PDF",
                plan.renderer.as_str()
            );
            events.retain(|event| !raw_html(event));
        }
        let mut headings = HashMap::new();
        let mut heading_ids = HashSet::new();
        let mut links = HashMap::new();
        // bounded: one replacement per image in this capped fragment.
        let mut external_images = Vec::new();
        for index in 0..events.len() {
            match &events[index] {
                Event::Html(_) |
                Event::InlineHtml(_) |
                Event::Start(Tag::HtmlBlock) => {
                    bail!("raw HTML is not supported in shared Markdown")
                },
                Event::Start(Tag::Image { dest_url, .. }) => {
                    if crate::publication::icon::Icon::parse_uri(dest_url)?
                        .is_some()
                    {
                        ensure!(
                            matches!(
                                events.get(index + 1),
                                Some(Event::End(TagEnd::Image))
                            ),
                            "decorative icons must have empty alternative text"
                        );
                        continue;
                    }
                    let mut alt = String::new();
                    let mut end = index + 1;
                    for part in &events[index + 1..] {
                        match part {
                            Event::End(TagEnd::Image) => break,
                            Event::Text(text) | Event::Code(text) => {
                                alt.push_str(text)
                            },
                            Event::SoftBreak | Event::HardBreak => {
                                alt.push(' ')
                            },
                            Event::Start(Tag::Image { .. }) => {
                                bail!("nested Markdown images are unsupported")
                            },
                            _ => {},
                        }
                        end += 1;
                    }
                    ensure!(
                        !alt.trim().is_empty() && alt.len() <= 1024,
                        "Markdown image alternative text must be nonempty and \
                         at most 1024 bytes"
                    );
                    match plan.images.image(fragment, dest_url)? {
                        Some(path) => {
                            let path = path.to_owned();
                            if let Event::Start(Tag::Image {
                                dest_url, ..
                            }) = &mut events[index]
                            {
                                *dest_url = path.into();
                            }
                        },
                        None if site.is_some() => {
                            // An offline PDF represents external images using
                            // the author's alt text.
                            external_images.push((index..=end, alt));
                        },
                        None if url::Url::parse(dest_url).is_ok_and(
                            |url| matches!(url.scheme(), "http" | "https"),
                        ) =>
                        {
                            // A remote image is embedded only when its host
                            // is allowed and its bytes were fetched or cached.
                            tracing::warn!(
                                code = "remote-image-not-embedded",
                                "remote image {dest_url} is not embedded: its \
                                 host is not on the ga:remoteImageSource \
                                 allowlist, or it was not fetched or cached"
                            );
                            external_images.push((index..=end, alt));
                        },
                        None => {
                            bail!(
                                "Markdown image reference has no retained \
                                 image bytes: {dest_url}"
                            )
                        },
                    }
                },
                Event::Start(Tag::Table(columns)) => {
                    ensure!(
                        columns.len() <= 32,
                        "table exceeds 32-column rendering limit"
                    )
                },
                Event::Start(Tag::Heading { .. }) => {
                    let mut text = String::new();
                    for event in &events[index + 1..] {
                        match event {
                            Event::End(TagEnd::Heading(_)) => break,
                            Event::Text(part) | Event::Code(part) => {
                                text.push_str(part)
                            },
                            _ => {},
                        }
                    }
                    let slug = slug(&text);
                    let occurrence =
                        headings.entry(slug.clone()).or_insert(0usize);
                    let suffix = if *occurrence == 0 {
                        slug
                    } else {
                        format!("{slug}-{occurrence}")
                    };
                    *occurrence += 1;
                    if let Event::Start(Tag::Heading { id, .. }) =
                        &mut events[index]
                    {
                        let label = format!("{prefix}-h-{suffix}");
                        ensure!(
                            heading_ids.insert(label.clone()),
                            "duplicate heading or explicit anchor {label}"
                        );
                        *id = Some(label.into());
                    }
                },
                Event::Start(Tag::Link { dest_url, .. }) => {
                    if crate::publication::badge::label(dest_url).is_some() ||
                        crate::publication::temporal::lexical(dest_url)
                            .is_some() ||
                        crate::publication::content_blocks::table_reference(
                            dest_url,
                        )
                        .is_some()
                    {
                        continue;
                    }
                    if let Some(anchor) =
                        crate::publication::anchor::label(dest_url)
                    {
                        let label = format!("{prefix}-h-{anchor}");
                        ensure!(
                            heading_ids.insert(label.clone()),
                            "duplicate explicit anchor {anchor}"
                        );
                        if let Event::Start(Tag::Link { dest_url, .. }) =
                            &mut events[index]
                        {
                            *dest_url = format!(
                                "{}{label}",
                                crate::publication::anchor::PREFIX
                            )
                            .into();
                        }
                        continue;
                    }
                    let original = dest_url.to_string();
                    let resolved = if let Some(resolved) = links.get(&original)
                    {
                        resolved
                    } else {
                        let resolved = if let Some(site) = site &&
                            !original.starts_with('#')
                        {
                            site.pdf_link(plan, fragment, &original)?
                        } else {
                            match plan.images.link(fragment, &original) {
                                Some(url) => url.to_owned(),
                                None => plan.link(&original, prefix).await?,
                            }
                        };
                        links.entry(original).or_insert(resolved)
                    }
                    .clone();
                    if let Event::Start(Tag::Link { dest_url, .. }) =
                        &mut events[index]
                    {
                        *dest_url = resolved.into();
                    }
                },
                _ => {},
            }
        }
        // Website pages can contain multiple fragments. A heading outside
        // this fragment keeps its resolved website destination.
        let mut cross_fragment = HashMap::new(); // bounded: links in this fragment.
        for (original, resolved) in links {
            if original.starts_with('#') &&
                resolved != format!("#{prefix}") &&
                !heading_ids.contains(resolved.trim_start_matches('#'))
            {
                let Some(site) = site else {
                    bail!("unresolved local heading reference {original}");
                };
                cross_fragment.insert(
                    resolved,
                    site.pdf_link(plan, fragment, &original)?,
                );
            }
        }
        if !cross_fragment.is_empty() {
            for event in &mut events {
                if let Event::Start(Tag::Link { dest_url, .. }) = event &&
                    let Some(href) = cross_fragment.get(dest_url.as_ref())
                {
                    *dest_url = href.clone().into();
                }
            }
        }
        for (range, alt) in external_images.into_iter().rev() {
            events.splice(range, [Event::Text(alt.into())]);
        }
        let events = super::class_diagram::resolve(events, |iri| {
            if let Some(site) = site {
                let subject = oxrdf::NamedNode::new(iri)?;
                if let Some(anchor) = plan.content_anchor(&subject) {
                    return Ok(anchor.to_owned());
                }
                return site.pdf_link(plan, fragment, iri);
            }
            plan.diagram_link(iri)
        })?;
        Ok(Self {
            events,
            base_level,
            heading_depth,
            component_depth,
            abbreviations: plan.abbreviations.clone(),
            conformance: plan.conformance,
        })
    }

    pub fn with_events(&self, events: Vec<Event<'a>>) -> Self {
        Self {
            events,
            abbreviations: self.abbreviations.clone(),
            conformance: self.conformance,
            base_level: self.base_level,
            heading_depth: self.heading_depth,
            component_depth: self.component_depth,
        }
    }

    /// Place the fragment's leading heading at `depth` below its component.
    pub(super) fn set_heading_depth(&mut self, depth: usize) {
        self.heading_depth = depth;
    }

    pub fn depth(&self, level: HeadingLevel) -> usize {
        level as usize - self.base_level + self.heading_depth
    }

    pub fn html(&self) -> Result<String> {
        let events = self.events.iter().cloned().map(|event| {
            match event {
                Event::Start(Tag::Heading { level, id, classes, attrs }) => {
                    let logical = self.depth(level) + self.component_depth + 1;
                    if logical > 6 {
                        let (_, aria) = heading_level(logical);
                        return Event::Html(
                            format!(
                                "<h6{aria} id=\"{}\">",
                                html_escape(id.as_deref().unwrap_or_default())
                            )
                            .into(),
                        );
                    }
                    Event::Start(Tag::Heading {
                        level: shifted(
                            self.depth(level) + self.component_depth - 1,
                        ),
                        id,
                        classes,
                        attrs,
                    })
                },
                Event::End(TagEnd::Heading(level)) => {
                    Event::End(TagEnd::Heading(shifted(
                        self.depth(level) + self.component_depth - 1,
                    )))
                },
                event => event,
            }
        });
        let mut output = String::new();
        pulldown_cmark::html::push_html(
            &mut output,
            self.abbreviations
                .html(
                    self.conformance
                        .html(super::markdown_html::events(events)?)
                        .into_iter(),
                )?
                .into_iter(),
        );
        Ok(output)
    }
}

fn shifted(depth: usize) -> HeadingLevel {
    match depth {
        1 => HeadingLevel::H3,
        2 => HeadingLevel::H4,
        3 => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}

fn slug(text: &str) -> String {
    let mut output = String::new();
    for character in text.to_lowercase().chars() {
        if character.is_alphanumeric() {
            output.push(character);
        } else if (character.is_whitespace() || character == '-') &&
            !output.ends_with('-')
        {
            output.push('-');
        }
    }
    if output.trim_matches('-').is_empty() {
        "heading".into()
    } else {
        output.trim_matches('-').to_owned()
    }
}

pub(super) fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(super) fn quote(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}

/// HTML has six heading tags; ARIA preserves deeper semantic book levels.
pub(super) fn heading_level(logical: usize) -> (usize, String) {
    let attributes = if logical > 6 {
        format!(" role=\"heading\" aria-level=\"{logical}\"")
    } else {
        String::new()
    };
    (logical.min(6), attributes)
}

/// Emit the same escaped, linked heading for authored and generated sections.
pub(super) fn structural_heading(
    logical_level: usize,
    title: &str,
    anchor: &str,
) -> String {
    assert!(
        logical_level > 0,
        "structural heading level must be positive"
    );
    let (level, attributes) = heading_level(logical_level);
    format!(
        "<h{level}{attributes}>{}{}</h{level}>",
        html_escape(title),
        permalink(anchor)
    )
}

/// A single permalink implementation keeps structural and prose headings
/// aligned.
pub(super) fn permalink(anchor: &str) -> String {
    format!(
        "<a class=\"self-link\" href=\"#{}\" aria-label=\"Link to this \
         section\">§</a>",
        html_escape(anchor)
    )
}

#[cfg(test)]
mod structural_heading_tests {
    #[test]
    fn title_anchor_and_deep_heading_levels_keep_their_semantics() {
        let html = super::structural_heading(8, "Title <em>&", "section\"<&");
        let document = scraper::Html::parse_fragment(&html);
        let heading = document
            .select(&scraper::Selector::parse("h6").unwrap())
            .next()
            .unwrap();
        assert_eq!(heading.value().attr("role"), Some("heading"));
        assert_eq!(heading.value().attr("aria-level"), Some("8"));
        assert_eq!(heading.text().collect::<String>(), "Title <em>&§");
        assert!(
            heading
                .select(&scraper::Selector::parse("em").unwrap())
                .next()
                .is_none()
        );
        let link = heading
            .select(&scraper::Selector::parse("a.self-link").unwrap())
            .next()
            .unwrap();
        assert_eq!(link.value().attr("href"), Some("#section\"<&"));
        assert_eq!(
            link.value().attr("aria-label"),
            Some("Link to this section")
        );
    }
}
