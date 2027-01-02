//! The HTML elements that Markdown may contain, because every output can
//! show them: H<sub>2</sub>O, keys, marked, added and removed text, and
//! definition lists. Collectors write other notations of the same things as
//! these elements, so renderers know one form of each.
//!
//! After [`shown`], an [`Event::InlineHtml`] is an element that is shown and
//! an [`Event::Html`] is markup that is not.
use pulldown_cmark::{CowStr, Event, Tag, TagEnd};

/// One element. Its attributes are not kept, except the name of an emoji.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Element {
    Subscript,
    Superscript,
    Key,
    Marked,
    Added,
    Removed,
    /// A remark of a reviewer.
    Remark,
    /// An emoji written as its name, such as `smile`.
    Emoji(String),
    Definitions,
    Term,
    Definition,
}

/// The start or the end of an element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElementTag {
    Start(Element),
    End(Element),
}

impl Element {
    /// The class of a remark, which has no element of its own.
    const REMARK: &str = "ga-remark";

    fn name(&self) -> &'static str {
        match self {
            Self::Subscript => "sub",
            Self::Superscript => "sup",
            Self::Key => "kbd",
            Self::Marked => "mark",
            Self::Added => "ins",
            Self::Removed => "del",
            Self::Remark => "span",
            Self::Emoji(_) => "g-emoji",
            Self::Definitions => "dl",
            Self::Term => "dt",
            Self::Definition => "dd",
        }
    }

    /// Whether it stands between blocks, and not in a line of text.
    fn is_block(&self) -> bool {
        matches!(
            self,
            Self::Definitions | Self::Term | Self::Definition
        )
    }

    /// The element as a page's Markdown has it.
    pub fn markdown(&self, content: &str) -> String {
        let name = self.name();
        match self {
            Self::Remark => {
                format!(
                    "<{name} class=\"{}\">{content}</{name}>",
                    Self::REMARK
                )
            },
            Self::Emoji(alias) => {
                format!("<{name} alias=\"{alias}\">{content}</{name}>")
            },
            Self::Definitions | Self::Term | Self::Definition => {
                // Blank lines let the content be Markdown.
                format!(
                    "<{name}>\n\n{}\n\n</{name}>\n\n",
                    content.trim_matches('\n')
                )
            },
            _ => format!("<{name}>{content}</{name}>"),
        }
    }

    /// The start tag on a web page.
    fn html(&self) -> String {
        match self {
            Self::Remark => format!("<span class=\"{}\">", Self::REMARK),
            Self::Emoji(alias) => {
                format!(
                    "<span class=\"ga-emoji\" role=\"img\" \
                     aria-label=\"{alias}\">"
                )
            },
            Self::Definitions => "<dl class=\"ga-definitions\">\n".to_owned(),
            _ => format!("<{}>", self.name()),
        }
    }

    /// The end tag on a web page.
    fn html_end(&self) -> String {
        match self {
            Self::Emoji(_) => "</span>".to_owned(),
            Self::Definitions | Self::Term | Self::Definition => {
                format!("</{}>\n", self.name())
            },
            _ => format!("</{}>", self.name()),
        }
    }

    /// The element of a start tag `name` with `attributes`.
    fn named(name: &str, attributes: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "sub" => Self::Subscript,
            "sup" => Self::Superscript,
            "kbd" => Self::Key,
            "mark" => Self::Marked,
            "ins" => Self::Added,
            "del" => Self::Removed,
            "dl" => Self::Definitions,
            "dt" => Self::Term,
            "dd" => Self::Definition,
            "span"
                if attributes.trim() ==
                    format!("class=\"{}\"", Self::REMARK) =>
            {
                Self::Remark
            },
            "g-emoji" => {
                let alias =
                    attributes.split_once("alias=\"")?.1.split('"').next()?;
                (!alias.is_empty() &&
                    alias.len() <= 64 &&
                    alias.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() ||
                            matches!(byte, b'_' | b'-' | b'+')
                    }))
                .then(|| Self::Emoji(alias.to_owned()))?
            },
            _ => return None,
        })
    }
}

/// A tag as an author wrote it.
enum Written<'a> {
    Start(Element),
    /// The name of an element that ends.
    End(&'a str),
}

impl<'a> Written<'a> {
    fn read(html: &'a str) -> Option<Self> {
        let tag = html.trim().strip_prefix('<')?.strip_suffix('>')?;
        if tag.contains(['<', '>']) || tag.ends_with('/') {
            return None;
        }
        if let Some(name) = tag.strip_prefix('/') {
            return Some(Self::End(name.trim_end()));
        }
        let (name, attributes) = tag
            .split_once(|ch: char| ch.is_ascii_whitespace())
            .unwrap_or((tag, ""));
        Element::named(name, attributes).map(Self::Start)
    }
}

impl ElementTag {
    /// The tag that an event after [`shown`] stands for.
    pub fn of(event: &Event<'_>) -> Option<Self> {
        let Event::InlineHtml(html) = event else {
            return None;
        };
        let html = html.trim();
        for element in [
            Element::Subscript,
            Element::Superscript,
            Element::Key,
            Element::Marked,
            Element::Added,
            Element::Removed,
            Element::Remark,
            Element::Definitions,
            Element::Term,
            Element::Definition,
        ] {
            if html == element.html().trim() {
                return Some(Self::Start(element));
            }
            if html == element.html_end().trim() {
                return Some(Self::End(element));
            }
        }
        let alias = html
            .strip_prefix(
                "<span class=\"ga-emoji\" role=\"img\" aria-label=\"",
            )?
            .strip_suffix("\">")?;
        Some(Self::Start(Element::Emoji(alias.to_owned())))
    }
}

/// What is open at one event.
enum Open {
    Tag,
    Element { index: usize, element: Element },
}

/// Turn the elements of `events` that have both their tags, around content
/// that is whole, into what a page shows. All other markup is left to its
/// caller as [`Event::Html`].
pub fn shown(mut events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    // bounded: the caller's Markdown budget.
    let mut open: Vec<Open> = Vec::new();
    let mut tags: Vec<(usize, String)> = Vec::new();
    let mut in_block = false;
    for (index, event) in events.iter().enumerate() {
        match event {
            // Each tag between blocks is a block of its own.
            Event::Start(Tag::HtmlBlock) => in_block = true,
            Event::End(TagEnd::HtmlBlock) => in_block = false,
            Event::Start(_) => open.push(Open::Tag),
            Event::End(_) => {
                // An element that is still open here crosses this end.
                while let Some(Open::Element { .. }) = open.pop() {}
            },
            Event::Html(html) | Event::InlineHtml(html) => {
                match Written::read(html) {
                    Some(Written::Start(element))
                        if element.is_block() == in_block =>
                    {
                        open.push(Open::Element { index, element });
                    },
                    Some(Written::End(name)) => {
                        if let Some(Open::Element { index: start, element }) =
                            open.last() &&
                            element.name().eq_ignore_ascii_case(name)
                        {
                            tags.push((*start, element.html()));
                            tags.push((index, element.html_end()));
                            open.pop();
                        }
                    },
                    _ => {},
                }
            },
            _ => {},
        }
    }
    for event in &mut events {
        if let Event::InlineHtml(html) = event {
            *event = Event::Html(std::mem::replace(html, CowStr::Borrowed("")));
        }
    }
    for (index, html) in tags {
        events[index] = Event::InlineHtml(html.into());
    }
    events
}

#[cfg(test)]
mod tests {
    use {super::*, pulldown_cmark::Parser};

    fn page(source: &str) -> String {
        let events = crate::markdown::semantic_events(
            Parser::new_ext(source, crate::markdown::options()).collect(),
        );
        let mut html = String::new();
        pulldown_cmark::html::push_html(
            &mut html,
            events
                .into_iter()
                .filter(|event| !matches!(event, Event::Html(_))),
        );
        html
    }

    #[test]
    fn elements_are_shown_without_their_attributes() {
        assert_eq!(
            page(
                "H<sub>2</sub>O <kbd class=\"x\" onclick=\"bad()\">Tab</kbd> \
                 <mark>a **b**</mark>"
            ),
            "<p>H<sub>2</sub>O <kbd>Tab</kbd> <mark>a \
             <strong>b</strong></mark></p>\n"
        );
    }

    #[test]
    fn an_element_that_is_not_whole_leaves_only_its_text() {
        for (source, expected) in [
            ("a <sub>b", "<p>a b</p>\n"),
            ("a</sub> b", "<p>a b</p>\n"),
            ("*a <mark>b* c</mark>", "<p><em>a b</em> c</p>\n"),
            ("<mark>a\n\nb</mark>", "<p>a</p>\n<p>b</p>\n"),
            ("<span style=\"x\">a</span>", "<p>a</p>\n"),
            ("a <dl>b</dl>", "<p>a b</p>\n"),
            ("<mark>\n\na\n\n</mark>\n", "<p>a</p>\n"),
        ] {
            assert_eq!(page(source), expected, "{source}");
        }
    }

    #[test]
    fn a_definition_list_has_markdown() {
        let list = Element::Definitions.markdown(&format!(
            "{}{}",
            Element::Term.markdown("Quay"),
            Element::Definition.markdown("Where *ships* lie.\n\n- one")
        ));
        let html = page(&list);
        assert!(
            html.contains("<dl class=\"ga-definitions\">"),
            "{html}"
        );
        assert!(html.contains("<dt>"), "{html}");
        assert!(
            html.contains("<p>Where <em>ships</em> lie.</p>"),
            "{html}"
        );
        assert!(html.contains("<li>one</li>"), "{html}");
        assert!(html.contains("</dd>\n</dl>"), "{html}");
    }

    #[test]
    fn each_tag_is_known_again_after_it_is_shown() {
        for element in [
            Element::Subscript,
            Element::Remark,
            Element::Emoji("smile".into()),
            Element::Key,
        ] {
            let source = format!("a {}", element.markdown("x"));
            let events = shown(Parser::new(&source).collect());
            let tag = events.iter().find_map(ElementTag::of);
            assert_eq!(tag, Some(ElementTag::Start(element)), "{source}");
        }
    }
}
