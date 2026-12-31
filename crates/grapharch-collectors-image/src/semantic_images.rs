//! Safe authored SVG objects become ordinary retained Markdown images.
use {
    anyhow::{Result, ensure},
    grapharch_core::image_hints::{CssLength, ImageHints},
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    regex::Regex,
    scraper::{Html, Selector},
    std::sync::LazyLock,
};

/// An object element.
static OBJECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<object\b[^>]*>.*?</object\s*>").expect("valid pattern")
});
/// A figure that holds only one retained image.
static IMAGE_FIGURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?is)<figure(?:\s+markdown)?(?: data-grapharch-line="[0-9]+")?\s*>\s*(!\[[^\n]*?\]\(<[^>]+> "grapharch:image [^\n]*?"\))\s*</figure\s*>"#,
    )
    .expect("valid pattern")
});

pub fn normalize(body: &str) -> Result<String> {
    if !OBJECT.is_match(body) {
        return Ok(body.to_owned());
    }
    ensure!(
        body.len() <= 1024 * 1024,
        "SVG object source exceeds 1 MiB"
    );
    // Code spans and blocks arrive in source order and never overlap, so
    // they are merged with the ordered object matches as a stream: nothing
    // proportional to the number of code ranges is retained.
    let mut protected =
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
            .scan(None, |block, (event, range)| {
                Some(match event {
                    Event::Start(Tag::CodeBlock(_)) => {
                        *block = Some(range.start);
                        None
                    },
                    Event::End(TagEnd::CodeBlock) => {
                        block.take().map(|start| start..range.end)
                    },
                    Event::Code(_) => Some(range),
                    _ => None,
                })
            })
            .flatten()
            .peekable();
    let selector = Selector::parse("object").expect("constant object selector");
    let mut result = String::new();
    let mut offset = 0;
    let mut count = 0;
    for matched in OBJECT.find_iter(body) {
        while protected
            .next_if(|range| range.end <= matched.start())
            .is_some()
        {}
        if protected
            .peek()
            .is_some_and(|range| range.start <= matched.start())
        {
            continue;
        }
        count += 1;
        ensure!(
            count <= 128,
            "Markdown source exceeds SVG object budget"
        );
        let parsed = Html::parse_fragment(matched.as_str());
        let object = parsed.select(&selector).next().expect("matched object");
        let attributes = object.value();
        ensure!(
            attributes.attr("type") == Some("image/svg+xml") &&
                attributes.attrs().all(|(name, _)| {
                    matches!(
                        name,
                        "data" |
                            "type" |
                            "width" |
                            "height" |
                            "aria-label" |
                            "title"
                    )
                }),
            "authored objects support only SVG data, type, width, height, \
             aria-label and title attributes"
        );
        ensure!(
            object.children().all(|node| {
                node.value().is_text() ||
                    node.value().as_element().is_some_and(|element| {
                        matches!(
                            element.name(),
                            "a" | "p" |
                                "span" |
                                "em" |
                                "strong" |
                                "b" |
                                "i" |
                                "code" |
                                "br"
                        )
                    })
            }) && object.descendants().skip(1).all(|node| {
                node.value().as_element().is_none_or(|element| {
                    element
                        .attrs()
                        .all(|(name, _)| matches!(name, "href" | "title"))
                })
            }),
            "authored SVG object fallback may contain only text and simple \
             inline markup"
        );
        let data = attributes
            .attr("data")
            .ok_or_else(|| anyhow::anyhow!("SVG object requires data"))?;
        ensure!(
            data.len() <= 4096 &&
                !data.contains(['<', '>', '\n', '\r', '\\']) &&
                !data.starts_with("//"),
            "SVG object requires a bounded local asset path"
        );
        let path = data.split('#').next().expect("split returns path");
        ensure!(
            !path.contains('?') &&
                path.ends_with(".svg") &&
                matches!(
                    url::Url::parse(data),
                    Err(url::ParseError::RelativeUrlWithoutBase)
                ),
            "SVG object requires a local .svg asset"
        );
        // The fallback stays the diagram's accessible text alternative.
        let fallback = object.text().collect::<Vec<_>>().join(" ");
        let fallback =
            fallback.split_whitespace().collect::<Vec<_>>().join(" ");
        let alt = [
            Some(fallback.as_str()),
            attributes.attr("aria-label"),
            attributes.attr("title"),
        ]
        .into_iter()
        .flatten()
        .find(|value| !value.trim().is_empty())
        .unwrap_or("Diagram");
        ensure!(
            alt.len() <= 1024,
            "SVG object text alternative exceeds 1024 bytes"
        );
        let hints = ImageHints {
            interactive_svg: true,
            width: attributes
                .attr("width")
                .map(CssLength::try_new)
                .transpose()?,
            height: attributes
                .attr("height")
                .map(CssLength::try_new)
                .transpose()?,
            title: attributes.attr("title").map(str::to_owned),
            ..ImageHints::default()
        };
        let alt = alt
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]");
        result.push_str(&body[offset..matched.start()]);
        result.push_str(&super::image_source::image(
            &format!("![{alt}"),
            data,
            &hints.encoded()?,
        ));
        offset = matched.end();
    }
    result.push_str(&body[offset..]);
    Ok(IMAGE_FIGURE.replace_all(&result, "$1").into_owned())
}

#[cfg(test)]
mod tests {
    use super::normalize;
    #[test]
    fn svg_objects_keep_asset_identifiers_and_never_execute_embeds() {
        let source = "<figure markdown>\n<object \
                      data=\"/diagrams/out/example.svg#darkable\" \
                      type=\"image/svg+xml\"></object>\n</figure>";
        let image = |markdown: &str| {
            pulldown_cmark::Parser::new(markdown)
                .find_map(|event| {
                    match event {
                        pulldown_cmark::Event::Start(
                            pulldown_cmark::Tag::Image {
                                dest_url, title, ..
                            },
                        ) => {
                            Some((
                                dest_url.to_string(),
                                grapharch_core::image_hints::ImageHints::parse(
                                    &title,
                                )
                                .unwrap(),
                            ))
                        },
                        _ => None,
                    }
                })
                .unwrap()
        };
        let normalized = normalize(source).unwrap();
        assert!(
            normalized.starts_with("![Diagram]("),
            "{normalized}"
        );
        let (url, hints) = image(&normalized);
        assert_eq!(url, "/diagrams/out/example.svg#darkable");
        assert!(hints.interactive_svg && hints.width.is_none());
        let sized = normalize(
            "<object data=\"a.svg\" type=\"image/svg+xml\" width=\"640\" \
             height=\"20em\">The <em>process</em> diagram</object>",
        )
        .unwrap();
        assert!(
            sized.starts_with("![The process diagram]("),
            "{sized}"
        );
        let (_, hints) = image(&sized);
        assert_eq!(hints.width.unwrap().css(), "640px");
        assert_eq!(hints.height.unwrap().css(), "20em");
        assert!(
            normalize(
                "<object data=\"a.svg\" \
                 type=\"image/svg+xml\"><script>x</script></object>"
            )
            .is_err()
        );
        assert!(
            normalize(
                "<object data=\"https://example.org/a.svg\" \
                 type=\"image/svg+xml\"></object>"
            )
            .is_err()
        );
        assert!(
            normalize(
                "<object data=\"a.svg\" type=\"image/svg+xml\" \
                 onload=\"evil()\"></object>"
            )
            .is_err()
        );
        let example = "```html\n<object data=\"a.svg\" \
                       type=\"image/svg+xml\"></object>\n```";
        assert_eq!(normalize(example).unwrap(), example);
        let inline = "An example: `<object data=\"a.svg\" \
                      type=\"image/svg+xml\"></object>`.";
        assert_eq!(normalize(inline).unwrap(), inline);
    }

    #[test]
    fn many_code_spans_without_objects_are_accepted() {
        let source = "Use `a` and `b`.\n".repeat(1300);
        assert_eq!(normalize(&source).unwrap(), source);
    }

    #[test]
    fn many_code_spans_around_an_object_keep_object_detection() {
        let mut source = "Use `a` and `b`.\n".repeat(1300);
        source.push_str(
            "\n<object data=\"a.svg\" type=\"image/svg+xml\"></object>\n",
        );
        source.push_str(&"`<object data=\"b.svg\"></object>`\n".repeat(3));
        let normalized = normalize(&source).unwrap();
        assert!(normalized.contains("![Diagram](<a.svg>"));
        assert_eq!(
            normalized.matches("<object data=\"b.svg\">").count(),
            3
        );
    }
}
