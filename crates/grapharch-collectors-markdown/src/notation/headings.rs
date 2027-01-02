//! `## Title {#id}`: the name that an author gives to a heading.
use {
    super::page::Edit,
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    regex::Regex,
    std::sync::LazyLock,
};

/// The attribute list at the end of a heading.
static ATTRIBUTES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[ \t]*\{:?[ \t]*([^{}\n]+?)[ \t]*\}[ \t]*$")
        .expect("valid pattern")
});

/// The empty link that places the anchor `name`.
pub(super) fn anchor(name: &str) -> String {
    format!("[]({}{name})", grapharch_core::anchor::PREFIX)
}

/// The words of the heading that is `source`.
pub(super) fn words(source: &str) -> String {
    let mut words = String::new();
    for event in Parser::new_ext(source, grapharch_core::markdown::options()) {
        if let Event::Text(text) | Event::Code(text) = event {
            words.push_str(&text);
        }
    }
    words
}

pub(super) fn normalize(body: &str) -> String {
    if !body.contains('#') || !body.contains('{') {
        return body.to_owned();
    }
    let mut edits = Vec::new(); // bounded: the headings of one page.
    // The last text of the heading that is being read, at its own level.
    let mut last = None;
    let mut depth = None;
    // Whether an image ends where that text starts.
    let mut follows_image = false;
    for (event, range) in
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
    {
        match event {
            Event::Start(Tag::Heading { .. }) => {
                depth = Some(0usize);
                last = None;
                follows_image = false;
            },
            Event::End(TagEnd::Heading(_)) => {
                depth = None;
                let Some(text) = last.take() else {
                    continue;
                };
                if let Some(edit) = named(body, text, follows_image) {
                    edits.push(edit);
                }
            },
            Event::Start(_) => {
                depth = depth.map(|depth| depth + 1);
                last = None;
            },
            Event::End(end) => {
                follows_image = end == TagEnd::Image;
                depth = depth.map(|depth| depth.saturating_sub(1));
            },
            Event::Text(_) if depth == Some(0) => {
                last = match last {
                    Some(std::ops::Range { start, end })
                        if end == range.start =>
                    {
                        Some(start..range.end)
                    },
                    _ => Some(range),
                };
            },
            _ => {
                last = None;
                follows_image = false;
            },
        }
    }
    if edits.is_empty() {
        return body.to_owned();
    }
    // A name that another heading has already leads there.
    crate::anchors::distinct(&Edit::apply(body, edits))
}

fn named(
    body: &str,
    text: std::ops::Range<usize>,
    follows_image: bool,
) -> Option<Edit> {
    let written = &body[text.clone()];
    let found = ATTRIBUTES.captures(written)?;
    // A list that directly follows an image says something about the image.
    if follows_image && found.get(0)?.start() == 0 {
        return None;
    }
    let mut name = None;
    for attribute in found[1].split_whitespace() {
        if let Some(id) = attribute.strip_prefix('#') {
            name = name.or(Some(id));
        } else if !attribute.starts_with('.') && !attribute.contains('=') {
            return None;
        }
    }
    let link = anchor(name?);
    grapharch_core::anchor::label(
        link.strip_prefix("[](")?.strip_suffix(')')?,
    )?;
    let start = text.start + found.get(0)?.start();
    Some(Edit::new(start..text.end, link))
}
