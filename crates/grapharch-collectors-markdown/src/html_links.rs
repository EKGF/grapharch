//! Authored HTML links become ordinary Markdown links.
use {
    grapharch_core::markdown::options,
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    scraper::{Html, Selector},
    std::{ops::Range, sync::LazyLock},
};

static LINK: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href]").expect("valid selector"));

/// The opening tag of a link that Markdown can express.
struct Opening {
    range:       Range<usize>,
    destination: String,
    title:       Option<String>,
}

impl Opening {
    fn read(tag: &str, range: Range<usize>) -> Option<Self> {
        let parsed = Html::parse_fragment(tag);
        let link = parsed.select(&LINK).next()?.value();
        let destination = link.attr("href")?.trim();
        // A page never gets a link that runs a script.
        let safe = match url::Url::parse(destination) {
            Ok(url) => matches!(url.scheme(), "http" | "https" | "mailto"),
            Err(error) => error == url::ParseError::RelativeUrlWithoutBase,
        };
        (safe &&
            !destination.is_empty() &&
            !destination.contains(['<', '>', '\\', '\n', '\r']))
        .then(|| {
            Self {
                range,
                destination: destination.replace('&', "&amp;"),
                title: link
                    .attr("title")
                    .map(|title| {
                        title.split_whitespace().collect::<Vec<_>>().join(" ")
                    })
                    .filter(|title| !title.is_empty()),
            }
        })
    }

    /// What ends the Markdown link.
    fn closing(&self) -> String {
        let title = self.title.as_ref().map(|title| {
            format!(
                " \"{}\"",
                title
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('&', "&amp;")
            )
        });
        format!(
            "](<{}>{})",
            self.destination,
            title.unwrap_or_default()
        )
    }
}

/// Whether `link` is one Markdown link and nothing else.
fn is_one_link(link: &str) -> bool {
    let mut events = Parser::new_ext(link, options()).into_offset_iter();
    matches!(
        events.next(),
        Some((Event::Start(Tag::Paragraph), _))
    ) && matches!(
        events.next(),
        Some((Event::Start(Tag::Link { .. }), range)) if range == (0..link.len())
    )
}

/// `body` with each `<a href="…">text</a>` of its text as a Markdown link.
/// Other attributes, such as `target`, have no meaning in Markdown. A link
/// that Markdown cannot express stays as it is.
pub fn normalize(body: &str) -> String {
    if !body.contains("<a") && !body.contains("<A") {
        return body.to_owned();
    }
    let mut changes: Vec<(Range<usize>, String)> = Vec::new(); // bounded: caller's 1 MiB source.
    let mut open: Option<Opening> = None;
    let mut inside = false;
    for (event, range) in Parser::new_ext(body, options()).into_offset_iter() {
        match event {
            Event::InlineHtml(tag) if tag.eq_ignore_ascii_case("</a>") => {
                let Some(opening) = open.take() else { continue };
                let text = &body[opening.range.end..range.start];
                let closing = opening.closing();
                if text.trim().is_empty() ||
                    !is_one_link(&format!("[{text}{closing}"))
                {
                    continue;
                }
                // The lines of the source stay where they are.
                let lines = body[opening.range.clone()].matches('\n').count();
                changes.push((
                    opening.range,
                    format!("[{}", "\n".repeat(lines.min(1))),
                ));
                changes.push((range, closing));
            },
            Event::InlineHtml(tag)
                if tag.starts_with("<a") || tag.starts_with("<A") =>
            {
                open = Opening::read(&tag, range).filter(|_| !inside);
            },
            // The text of a link is in one block and has no other link.
            Event::Start(Tag::Link { .. }) => {
                open = None;
                inside = true;
            },
            Event::End(TagEnd::Link) => inside = false,
            Event::Start(Tag::Paragraph) |
            Event::End(
                TagEnd::Paragraph |
                TagEnd::Heading(_) |
                TagEnd::Item |
                TagEnd::TableCell,
            ) => open = None,
            _ => {},
        }
    }
    let mut result = String::with_capacity(body.len());
    let mut copied = 0;
    for (range, replacement) in changes {
        result.push_str(&body[copied..range.start]);
        result.push_str(&replacement);
        copied = range.end;
    }
    result.push_str(&body[copied..]);
    result
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn html_links_become_markdown_links() {
        for (html, markdown) in [
            (
                "<a href=\"https://example.org/a\" \
                 target=\"_blank\">GitHub</a>",
                "[GitHub](<https://example.org/a>)",
            ),
            (
                "See <A HREF='quay.md#deep' title='The \"deep\" quay'>**the** \
                 quay</A> | <a href=\"b.md\">b</a>.",
                "See [**the** quay](<quay.md#deep> \"The \\\"deep\\\" quay\") \
                 | [b](<b.md>).",
            ),
            (
                "- <a href=\"?a=1&amp;b=2\">query</a>",
                "- [query](<?a=1&amp;b=2>)",
            ),
            (
                "| a |\n| - |\n| <a href=\"b.md\">b</a> |",
                "| a |\n| - |\n| [b](<b.md>) |",
            ),
        ] {
            assert_eq!(normalize(html), markdown);
        }
    }

    #[test]
    fn what_markdown_cannot_express_stays() {
        for body in [
            "`<a href=\"b.md\">b</a>`",
            "```html\n<a href=\"b.md\">b</a>\n```",
            "<a href=\"javascript:alert(1)\">b</a>",
            "<a href=\"data:text/html,x\">b</a>",
            "<a id=\"quay\"></a>",
            "<a href=\"b.md\"></a>",
            "<a href=\"b.md\">[c](c.md)</a>",
            "<a href=\"b.md\">a ] b</a>",
            "<a href=\"b.md\">never closed\n\nnext</a>",
            "[text <a href=\"b.md\">b</a>](c.md)",
        ] {
            assert_eq!(normalize(body), body);
        }
    }
}
