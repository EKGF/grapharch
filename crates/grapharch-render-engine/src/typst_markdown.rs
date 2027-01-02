use {
    super::{
        markup::{Markdown, quote},
        typst_breaks::Breakable,
    },
    anyhow::{Result, bail},
    grapharch_core::markdown::elements::{Element, ElementTag},
    pulldown_cmark::{Alignment, CodeBlockKind, Event, Tag, TagEnd},
};

pub fn convert(markdown: &Markdown<'_>) -> Result<String> {
    let mut output = String::new();
    let mut containers = super::content_blocks::Containers::default();
    let mut code = None;
    let mut code_language = "";
    let mut example = false;
    let mut heading = None;
    let mut in_heading = false;
    // The names that an author gave a heading. They stand after it, because
    // a table of contents repeats what is in it.
    let mut names: Vec<&str> = Vec::new(); // bounded: one heading.
    let mut table_head = false;
    let mut table_subject = None;
    let mut in_table = false;
    let mut in_image = false;
    let mut inline_paragraph = false;
    let mut in_reference = false;
    let mut in_emoji = false;
    let events = super::image_variants::print_events(&markdown.events)?;
    let (mut notes, events) = super::footnotes::Notes::read(&events)?;
    let mut events = markdown.conformance.coalesce(events, " ");
    let captions = super::table_captions::TableCaptions::take(&mut events)?;
    let mut table_figure = false;
    let subjects = super::rdf_tables::subjects(&mut events)?;
    for (index, event) in events.iter().enumerate() {
        if in_image {
            if matches!(event, Event::End(TagEnd::Image)) {
                in_image = false;
            }
            continue;
        }
        // A numbered cross-reference renders the referenced figure's number;
        // its link text serves renderers without numbering.
        if in_reference {
            if matches!(event, Event::End(TagEnd::Link)) {
                in_reference = false;
            }
            continue;
        }
        if in_emoji {
            in_emoji = ElementTag::of(event).is_none();
            continue;
        }
        if let Some(tag) = ElementTag::of(event) {
            in_emoji = matches!(tag, ElementTag::Start(Element::Emoji(_)));
            output.push_str(&super::typst_elements::markup(&tag));
            continue;
        }
        match event {
            Event::FootnoteReference(label) => {
                output.push_str(&notes.typst(label, markdown)?)
            },
            Event::Start(tag) => {
                match tag {
                    Tag::Image { dest_url, title, .. } => {
                        if let Some(icon) =
                            grapharch_core::icon::Icon::parse_uri(dest_url)?
                        {
                            // Decorative, like the hidden HTML icon: an
                            // artifact is not read by assistive technology.
                            output.push_str(&format!(
                                "#box[#pdf.artifact[#image(bytes({}), format: \
                                 \"svg\", width: {}em)]]",
                                quote(&icon.svg()?),
                                icon.em()
                            ));
                            in_image = true;
                            continue;
                        }
                        let mut alt = String::new();
                        for event in &events[index + 1..] {
                            match event {
                                Event::End(TagEnd::Image) => break,
                                Event::Text(text) | Event::Code(text) => {
                                    alt.push_str(text)
                                },
                                Event::SoftBreak | Event::HardBreak => {
                                    alt.push(' ')
                                },
                                _ => {},
                            }
                        }
                        let hints =
                            grapharch_core::image_hints::ImageHints::parse(
                                title,
                            )?;
                        output.push_str(
                            &if inline_paragraph || in_heading || in_table {
                                format!(
                                    "#box(image({}, alt: {}, height: 1em))",
                                    quote(dest_url),
                                    quote(&alt)
                                )
                            } else if hints.figure {
                                // Numbered by Typst; the theme places the
                                // caption.
                                format!(
                                    "#figure(image({}, alt: {}, width: 100%), \
                                     caption: [#text({})])",
                                    quote(dest_url),
                                    quote(&alt),
                                    quote(&alt)
                                )
                            } else {
                                format!(
                                    "#image({}, alt: {})",
                                    quote(dest_url),
                                    quote(&alt)
                                )
                            },
                        );
                        in_image = true;
                    },
                    Tag::Paragraph => {
                        let atomic = standalone_image(&events[index + 1..]);
                        inline_paragraph = !atomic;
                        output.push_str(
                            if atomic {
                                "#block(breakable: false)["
                            } else {
                                "#par["
                            },
                        );
                    },
                    Tag::Heading { level, id, .. } => {
                        heading = id.as_ref().map(ToString::to_string);
                        in_heading = true;
                        output.push_str(&format!(
                            "#heading(level: {})[",
                            markdown.depth(*level) + markdown.component_depth
                        ));
                    },
                    Tag::BlockQuote(kind) => {
                        if let Some(kind) = kind {
                            let label = super::callouts::label(*kind);
                            output.push_str(&format!(
                                "#ga-callout({}, kind: {})[",
                                quote(label),
                                quote(&label.to_ascii_lowercase())
                            ));
                        } else {
                            output.push_str("#quote(block: true)[");
                        }
                    },
                    Tag::CodeBlock(kind) => {
                        let lang = match kind {
                            CodeBlockKind::Fenced(language) => {
                                language.split_whitespace().next().unwrap_or("")
                            },
                            CodeBlockKind::Indented => "",
                        };
                        example = matches!(kind, CodeBlockKind::Fenced(info) if info.split_whitespace().skip(1).any(|field| field == "example"));
                        if example {
                            output.push_str("#ga-example[");
                        }
                        code = Some(String::new());
                        code_language = lang;
                    },
                    Tag::List(None) => output.push_str("#list("),
                    Tag::List(Some(start)) => {
                        output.push_str(&format!("#enum(start: {start}, "))
                    },
                    Tag::Item => output.push('['),
                    Tag::Emphasis => output.push_str("#emph["),
                    Tag::Strong => output.push_str("#strong["),
                    Tag::Strikethrough => output.push_str("#strike["),
                    Tag::Link { dest_url, .. } => {
                        if let Some(label) =
                            grapharch_core::content_blocks::table_reference(
                                dest_url,
                            )
                        {
                            output.push_str(&format!(
                                "#ref(label({}))",
                                quote(label)
                            ));
                            in_reference = true;
                            continue;
                        }
                        if let Some(label) =
                            grapharch_core::badge::label(dest_url)
                        {
                            output.push_str(&format!(
                                "#box(fill: rgb(\"#e9edf9\"), inset: 3pt, \
                                 radius: 2pt)[#text(fill: rgb(\"#424cb5\"), \
                                 weight: \"bold\")[{label}]]#box["
                            ));
                            continue;
                        }
                        if grapharch_core::temporal::lexical(dest_url).is_some() ||
                            grapharch_core::measure::semantic(dest_url)
                        {
                            // The display text renders every lexical
                            // component of the date or date-time, and all
                            // of a measure.
                            output.push_str("#text[");
                            continue;
                        }
                        if let Some(label) =
                            grapharch_core::anchor::label(dest_url)
                        {
                            if in_heading {
                                names.push(label);
                                output.push_str("#box[");
                                continue;
                            }
                            output.push_str(&format!(
                                "#box(width: 0pt, height: 0pt)[] \
                                 <{label}>#box["
                            ));
                            continue;
                        }
                        if dest_url.is_empty() {
                            output.push_str("#text[");
                            continue;
                        }
                        let destination =
                            if let Some(label) = dest_url.strip_prefix('#') {
                                format!("label({})", quote(label))
                            } else {
                                quote(dest_url)
                            };
                        output.push_str(&format!("#link({destination})["));
                    },
                    Tag::Table(columns) => {
                        table_subject = subjects.get(&index);
                        in_table = true;
                        let mut widths = columns
                            .iter()
                            .map(|alignment| {
                                if *alignment == Alignment::Right {
                                    "auto"
                                } else {
                                    "1fr"
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        if super::rdf_tables::matches(&events, index) {
                            widths = "30%, 1fr".into();
                        }
                        if columns.len() == 1 {
                            widths.push(',');
                        }
                        let alignments = columns
                            .iter()
                            .map(|alignment| {
                                match alignment {
                                    Alignment::Right => "right",
                                    Alignment::Center => "center",
                                    _ => "left",
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        if let Some(caption) = captions.get(index) {
                            // Numbered by Typst; the theme places the caption.
                            table_figure = true;
                            output.push_str(&format!(
                                "#block(width: 100%)[#show figure: set \
                                 block(breakable: true)\n#figure(kind: table, \
                                 supplement: [Table], numbering: \
                                 ga-table-numbering, caption: \
                                 [#text({})])[#set align(left)\n",
                                quote(caption.text())
                            ));
                        }
                        output.push_str(&format!(
                            "#ga-table(columns: ({widths}), align: \
                             ({alignments}), header-row: {}, ",
                            if table_subject.is_some() { 2 } else { 0 }
                        ));
                    },
                    Tag::TableHead => {
                        table_head = true;
                        output.push_str("table.header(");
                        if let Some(subject) = table_subject {
                            output.push_str(&super::rdf_tables::subject_typst(
                                subject,
                            ));
                        }
                    },
                    Tag::TableRow => {},
                    Tag::TableCell => {
                        output.push_str(
                            if table_head { "[#strong[" } else { "[" },
                        )
                    },
                    other => {
                        bail!(
                            "unsupported Markdown construct in Typst: \
                             {other:?}"
                        )
                    },
                }
            },
            Event::End(tag) => {
                match tag {
                    TagEnd::Paragraph => {
                        inline_paragraph = false;
                        output.push_str("]\n");
                    },
                    TagEnd::BlockQuote(_) => output.push_str("]\n"),
                    TagEnd::Heading(_) => {
                        in_heading = false;
                        output.push(']');
                        if let Some(id) = heading.take() {
                            output.push_str(&format!("#label({})", quote(&id)));
                        }
                        for name in names.drain(..) {
                            output.push_str(&format!(
                                "#metadata({0})#label({0})",
                                quote(name)
                            ));
                        }
                        output.push('\n');
                    },
                    TagEnd::CodeBlock => {
                        let source = code.take().ok_or_else(|| {
                            anyhow::anyhow!("unbalanced code block")
                        })?;
                        output.push_str(
                            &if code_language ==
                                grapharch_core::content_blocks::LANGUAGE
                            {
                                containers.typst(&source)?
                            } else if code_language ==
                                grapharch_class_diagram::legend::LANGUAGE
                            {
                                grapharch_renderers_class_diagram::typst(
                                    &source,
                                )?
                            } else {
                                super::code::typst(&source, code_language)?
                            },
                        );
                        if code_language ==
                            grapharch_core::content_blocks::LANGUAGE
                        {
                            in_table = containers.in_cell();
                        }
                        if example {
                            output.push(']');
                            example = false;
                        }
                        output.push('\n');
                    },
                    TagEnd::List(_) => output.push_str(")\n"),
                    TagEnd::Table => {
                        in_table = false;
                        output.push_str(")\n");
                        if std::mem::take(&mut table_figure) {
                            output.push_str("]]\n");
                        }
                    },
                    TagEnd::Item => output.push_str("],"),
                    TagEnd::TableCell => {
                        output.push_str(if table_head { "]]," } else { "]," })
                    },
                    TagEnd::TableHead => {
                        table_head = false;
                        output.push_str("),");
                    },
                    TagEnd::TableRow => {},
                    TagEnd::Emphasis |
                    TagEnd::Strong |
                    TagEnd::Strikethrough |
                    TagEnd::Link => output.push(']'),
                    other => {
                        bail!("unsupported Markdown ending in Typst: {other:?}")
                    },
                }
            },
            Event::Text(text) => {
                if let Some(code) = &mut code {
                    code.push_str(text);
                } else if in_heading {
                    output.push_str(&Breakable::table(text, in_table).text());
                } else {
                    output
                        .push_str(&markdown.conformance.typst(text, in_table));
                }
            },
            Event::Code(text) => {
                output.push_str(&Breakable::table(text, in_table).raw())
            },
            Event::SoftBreak => output.push(' '),
            Event::HardBreak => output.push_str("#linebreak()\n"),
            Event::Rule => {
                output.push_str("#line(length: 100%, stroke: 0.5pt)\n")
            },
            Event::TaskListMarker(checked) => {
                output.push_str(
                    if *checked {
                        "#text(\"[x] \")"
                    } else {
                        "#text(\"[ ] \")"
                    },
                )
            },
            other => bail!("unsupported Markdown event in Typst: {other:?}"),
        }
    }
    containers.finish()?;
    Ok(output)
}

// An image cannot split across pages. Its paragraph must not emit an empty
// first fragment, which would strand a preceding sticky heading on that page.
fn standalone_image(events: &[Event<'_>]) -> bool {
    if !matches!(
        events.first(),
        Some(Event::Start(Tag::Image { .. }))
    ) {
        return false;
    }
    events
        .iter()
        .position(|event| matches!(event, Event::End(TagEnd::Image)))
        .is_some_and(|end| {
            matches!(
                events.get(end + 1),
                Some(Event::End(TagEnd::Paragraph))
            )
        })
}

#[cfg(test)]
mod tests {
    use {super::standalone_image, pulldown_cmark::Parser};

    #[test]
    fn only_image_only_paragraphs_are_atomic() {
        for (body, expected) in [
            ("![A diagram](diagram.svg)", true),
            ("![A diagram](diagram.svg) and explanation", false),
            ("![First](first.svg) ![Second](second.svg)", false),
            ("ordinary paragraph", false),
        ] {
            let events: Vec<_> = Parser::new(body).collect();
            assert_eq!(standalone_image(&events[1..]), expected, "{body}");
        }
    }
}
