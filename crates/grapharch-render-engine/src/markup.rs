use {
    super::model::Plan,
    anyhow::{Result, bail, ensure},
    grapharch_core::reference::LinkMedium,
    pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd},
    std::collections::{HashMap, HashSet},
};

pub struct Markdown<'a> {
    // bounded: one fragment, capped at 1 MiB before parsing; never the corpus.
    pub abbreviations:   std::sync::Arc<super::abbreviations::Abbreviations>,
    pub events:          Vec<Event<'a>>,
    pub conformance:     super::normative::Conformance,
    base_level:          usize,
    heading_depth:       usize,
    pub component_depth: usize,
    named:               Option<NamedHeading>,
}

/// The heading of a term's fragment, whose anchor is that of the term.
#[derive(Clone, Debug)]
struct NamedHeading {
    id:     String,
    /// The anchor that it has without the term's name.
    former: String,
}

impl<'a> Markdown<'a> {
    pub async fn parse(
        body: &'a str,
        plan: &Plan,
        prefix: &str,
        fragment: &oxrdf::NamedNode,
        component_depth: usize,
    ) -> Result<Self> {
        Self::read(
            body,
            plan,
            prefix,
            fragment,
            component_depth,
            None,
            LinkMedium::Page,
        )
        .await
    }

    /// The Markdown of a document apart from its website, such as a PDF.
    pub async fn parse_with_site(
        body: &'a str,
        plan: &Plan,
        prefix: &str,
        fragment: &oxrdf::NamedNode,
        component_depth: usize,
        site: Option<&dyn super::site_links::SiteLinks>,
    ) -> Result<Self> {
        Self::read(
            body,
            plan,
            prefix,
            fragment,
            component_depth,
            site,
            LinkMedium::Document,
        )
        .await
    }

    async fn read(
        body: &'a str,
        plan: &Plan,
        prefix: &str,
        fragment: &oxrdf::NamedNode,
        component_depth: usize,
        site: Option<&dyn super::site_links::SiteLinks>,
        medium: LinkMedium,
    ) -> Result<Self> {
        ensure!(
            body.len() <= 1024 * 1024,
            "fragment exceeds Markdown rendering limit"
        );
        let options = grapharch_core::markdown::options();
        // bounded: maps and events refer only to this capped fragment.
        let body = plan.abbreviations.clean(body)?;
        let contextual =
            super::content_blocks::enclosing(plan, fragment, fragment, &body)
                .await?;
        let contextual =
            grapharch_core::footnotes::complete(&contextual, &contextual)?;
        let mut events = grapharch_core::mermaid::events(
            grapharch_core::markdown::semantic_events(match site {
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
        // Planning reported skipped levels and raw HTML as quality issues;
        // rendering applies their fallbacks.
        grapharch_core::markdown_outline::map_outline(base_level, &mut events)?;
        events.retain(|event| {
            !matches!(
                event,
                Event::Html(_) |
                    Event::InlineHtml(_) |
                    Event::Start(Tag::HtmlBlock) |
                    Event::End(TagEnd::HtmlBlock)
            )
        });
        let mut headings = HashMap::new();
        let mut heading_ids = HashSet::new();
        // The first heading of a term's fragment names the term.
        let mut term = plan.term_anchor(prefix);
        let mut named = None;
        let mut links = HashMap::new();
        // bounded: one replacement per image in this capped fragment.
        let mut external_images = Vec::new();
        for index in 0..events.len() {
            match &events[index] {
                Event::Start(Tag::Image { dest_url, .. }) => {
                    if grapharch_core::icon::Icon::parse_uri(dest_url)?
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
                    match plan.images.image(fragment, dest_url) {
                        Some(path) => {
                            ensure!(
                                !alt.trim().is_empty() && alt.len() <= 1024,
                                "Markdown image alternative text must be \
                                 nonempty and at most 1024 bytes"
                            );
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
                            // Collection reported why it is not published.
                            tracing::warn!(
                                code = "image-unresolved",
                                "image {dest_url} is not published; its \
                                 alternative text is shown instead"
                            );
                            external_images.push((index..=end, alt));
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
                        *id = Some(match term.take() {
                            Some(name) => {
                                let id = name.to_owned().into();
                                named = Some(NamedHeading {
                                    id:     name.to_owned(),
                                    former: label,
                                });
                                id
                            },
                            None => label.into(),
                        });
                    }
                },
                Event::Start(Tag::Link { dest_url, .. }) => {
                    if grapharch_core::badge::label(dest_url).is_some() ||
                        grapharch_core::temporal::lexical(dest_url).is_some() ||
                        grapharch_core::measure::semantic(dest_url) ||
                        grapharch_core::content_blocks::table_reference(
                            dest_url,
                        )
                        .is_some()
                    {
                        continue;
                    }
                    if let Some(anchor) =
                        grapharch_core::anchor::label(dest_url)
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
                                grapharch_core::anchor::PREFIX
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
        if let Some(NamedHeading { id, former }) = &named {
            let former = format!("#{former}");
            for event in &mut events {
                if let Event::Start(Tag::Link { dest_url, .. }) = event &&
                    dest_url.as_ref() == former
                {
                    *dest_url = format!("#{id}").into();
                }
            }
        }
        for (range, alt) in external_images.into_iter().rev() {
            events.splice(range, [Event::Text(alt.into())]);
        }
        if let Some(name) = term {
            // Without a heading, the term's anchor precedes its content.
            let anchor = Tag::Link {
                link_type: pulldown_cmark::LinkType::Inline,
                dest_url:  format!("{}{name}", grapharch_core::anchor::PREFIX)
                    .into(),
                title:     "".into(),
                id:        "".into(),
            };
            events.splice(0..0, [
                Event::Start(Tag::Paragraph),
                Event::Start(anchor),
                Event::End(TagEnd::Link),
                Event::End(TagEnd::Paragraph),
            ]);
        }
        let events =
            grapharch_renderers_class_diagram::resolve(events, |iri| {
                if let Some(site) = site {
                    let subject = oxrdf::NamedNode::new(iri)?;
                    if let Some(anchor) = plan.content_anchor(&subject) {
                        return Ok(Some(anchor.to_owned()));
                    }
                    return site.pdf_link(plan, fragment, iri).map(Some);
                }
                plan.diagram_link(iri, medium)
            })?;
        let events = match &plan.term_targets {
            Some(targets) => {
                super::term_links::TermLinks { targets, medium }.apply(events)
            },
            None => events,
        };
        Ok(Self {
            events,
            base_level,
            heading_depth,
            component_depth,
            named,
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
            named: self.named.clone(),
        }
    }

    /// The anchor that the heading `id` had before it was named after its
    /// term. Links to it from elsewhere still work.
    pub fn former_anchor(&self, id: &str) -> Option<Event<'static>> {
        let named = self.named.as_ref().filter(|named| named.id == id)?;
        Some(Event::InlineHtml(
            format!(
                "<span id=\"{}\"></span>",
                html_escape(&named.former)
            )
            .into(),
        ))
    }

    /// Place the fragment's leading heading at `depth` below its component.
    pub fn set_heading_depth(&mut self, depth: usize) {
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
        // bounded: this capped fragment.
        let mut with_former = Vec::with_capacity(self.events.len() + 1);
        for (event, source) in events.zip(&self.events) {
            with_former.push(event);
            if let Event::Start(Tag::Heading { id: Some(id), .. }) = source {
                with_former.extend(self.former_anchor(id));
            }
        }
        let events = with_former.into_iter();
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

pub fn html_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    let mut plain = 0;
    for (at, byte) in value.bytes().enumerate() {
        let entity = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\'' => "&#39;",
            _ => continue,
        };
        escaped.push_str(&value[plain..at]);
        escaped.push_str(entity);
        plain = at + 1;
    }
    escaped.push_str(&value[plain..]);
    escaped
}

pub fn quote(value: &str) -> String {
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
pub fn heading_level(logical: usize) -> (usize, String) {
    let attributes = if logical > 6 {
        format!(" role=\"heading\" aria-level=\"{logical}\"")
    } else {
        String::new()
    };
    (logical.min(6), attributes)
}

/// Emit the same escaped, linked heading for authored and generated chapters.
pub fn structural_heading(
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
pub fn permalink(anchor: &str) -> String {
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
