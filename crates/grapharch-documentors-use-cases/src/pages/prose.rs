//! Authored Markdown among generated content: nothing it opens reaches what
//! follows it, and its paragraphs are found as a reader sees them.
use {
    super::text::fenced,
    grapharch_core::{content_blocks::LANGUAGE, markdown::options},
    pulldown_cmark::{
        CodeBlockKind,
        Event,
        LinkType,
        OffsetIter,
        Parser,
        Tag,
        TagEnd,
    },
    std::ops::Range,
};

/// A paragraph that shows whether what is before it has ended.
const AFTER: &str = "grapharch-after-this";

/// Authored Markdown, without the indentation of its source.
#[derive(Clone, Copy)]
pub(super) struct Prose<'a>(&'a str);

/// One paragraph that is in no list, quotation or other block.
pub(super) struct Paragraph {
    pub(super) range:    Range<usize>,
    /// What a reader sees, without markup.
    pub(super) words:    String,
    /// Its source, in which each link states its own destination.
    pub(super) markdown: String,
}

impl<'a> Prose<'a> {
    pub(super) fn new(text: &'a str) -> Self { Self(text) }

    fn events(text: &str) -> OffsetIter<'_> {
        Parser::new_ext(text, options()).into_offset_iter()
    }

    /// The text, with an end for the block that it leaves open. Code that is
    /// written in the language of generated containers is ordinary code.
    pub(super) fn closed(self) -> String {
        let mut text = self.unmarked();
        if let Some(open) = Self::open(&text) {
            if let Some(end) = Self::end(&text[open..]) {
                text.push('\n');
                text.push_str(&end);
            }
            if Self::open(&text).is_some() {
                return fenced("markdown", self.0);
            }
        }
        text
    }

    fn unmarked(self) -> String {
        let blocks: Vec<usize> = Self::events(self.0)
            .filter_map(|(event, range)| {
                match event {
                    Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(
                        info,
                    ))) if info.as_ref() == LANGUAGE => Some(range.start),
                    _ => None,
                }
            })
            .collect(); // bounded: one text.
        let mut text = self.0.to_owned();
        for start in blocks.into_iter().rev() {
            let line = text[start..].lines().next().unwrap_or_default();
            let fence =
                line.len() - line.trim_start_matches([' ', '`', '~']).len();
            text.replace_range(start + fence..start + line.len(), "json");
        }
        text
    }

    /// Where the block starts that would take in what comes after `text`.
    fn open(text: &str) -> Option<usize> {
        let followed = format!("{text}\n\n{AFTER}\n");
        let after = text.len() + 2;
        let mut depth = 0_usize;
        let mut last = 0;
        for (event, range) in Self::events(&followed) {
            match event {
                Event::Start(tag) => {
                    if depth == 0 {
                        last = range.start;
                        if last == after && matches!(tag, Tag::Paragraph) {
                            return None;
                        }
                    }
                    depth += 1;
                },
                Event::End(_) => depth = depth.saturating_sub(1),
                _ => {},
            }
        }
        Some(last)
    }

    /// What ends the code or HTML at the start of `block`.
    fn end(block: &str) -> Option<String> {
        let block = block.trim_start();
        let mark = block.chars().next()?;
        if matches!(mark, '`' | '~') {
            return Some(
                block.chars().take_while(|c| *c == mark).collect(), /* bounded: one fence. */
            );
        }
        let start: String =
            block.chars().take(9).collect::<String>().to_lowercase();
        [
            ("<!--", "-->"),
            ("<![cdata[", "]]>"),
            ("<!", ">"),
            ("<?", "?>"),
            ("<pre", "</pre>"),
            ("<script", "</script>"),
            ("<style", "</style>"),
            ("<textarea", "</textarea>"),
        ]
        .iter()
        .find(|(open, _)| start.starts_with(open))
        .map(|(_, end)| (*end).to_owned())
    }

    /// The paragraphs that are in no other block.
    pub(super) fn paragraphs(self) -> Vec<Paragraph> {
        let mut paragraphs = Vec::new(); // bounded: one text.
        let mut depth = 0_usize;
        let mut reading: Option<Reading> = None;
        for (event, range) in Self::events(self.0) {
            match &event {
                Event::Start(tag) => {
                    if depth == 0 && matches!(tag, Tag::Paragraph) {
                        reading = Some(Reading::default());
                    }
                    depth += 1;
                },
                Event::End(_) => depth = depth.saturating_sub(1),
                _ => {},
            }
            let Some(paragraph) = &mut reading else {
                continue
            };
            if matches!(event, Event::End(TagEnd::Paragraph)) {
                paragraphs.extend(
                    reading
                        .take()
                        .map(|reading| reading.paragraph(self.0, range)),
                );
            } else {
                paragraph.event(self.0, event, range);
            }
        }
        paragraphs
    }
}

/// A paragraph while its events are read.
#[derive(Default)]
struct Reading {
    words: String,
    // bounded: the links of one paragraph.
    links: Vec<(Range<usize>, String)>,
}

impl Reading {
    fn event(&mut self, text: &str, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Text(part) | Event::Code(part) => self.words.push_str(&part),
            Event::SoftBreak | Event::HardBreak => self.words.push(' '),
            // The definition of a link is elsewhere in the text.
            Event::Start(Tag::Link {
                link_type:
                    LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut,
                dest_url,
                title,
                ..
            }) => {
                let label = Self::label(&text[range.clone()]);
                let mut link = format!(
                    "[{label}](<{}>",
                    dest_url.replace('<', "%3C").replace('>', "%3E")
                );
                if !title.is_empty() {
                    link.push_str(&format!(
                        " \"{}\"",
                        title.replace('\\', "\\\\").replace('"', "\\\"")
                    ));
                }
                link.push(')');
                self.links.push((range, link));
            },
            _ => {},
        }
    }

    /// What is in the first brackets of a link.
    fn label(link: &str) -> &str {
        let mut depth = 0_usize;
        let mut escaped = false;
        for (at, c) in link.char_indices() {
            match c {
                _ if escaped => {
                    escaped = false;
                    continue;
                },
                '\\' => escaped = true,
                '[' => depth += 1,
                ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return &link[1..at];
                    }
                },
                _ => {},
            }
        }
        link
    }

    fn paragraph(self, text: &str, range: Range<usize>) -> Paragraph {
        let mut markdown = text[range.clone()].to_owned();
        for (link, inline) in self.links.into_iter().rev() {
            markdown.replace_range(
                link.start - range.start..link.end - range.start,
                &inline,
            );
        }
        Paragraph {
            range,
            words: self
                .words
                .split_whitespace()
                .collect::<Vec<_>>() // bounded: one paragraph.
                .join(" "),
            markdown: markdown.trim().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_is_left_open_reaches_what_follows() {
        for text in [
            "Run:\n\n```sh\nls",
            "Run:\n\n````sh\nls\n```\n",
            "Run:\n\n~~~\nls\n```",
            "<!-- a\n\nb",
            "<pre>\na\n\nb",
            "<PRE class=\"x\">\na",
            "<script>\na\n\nb",
            "<style>\na",
            "<textarea>\na",
            "<?php\n\na",
            "<!DOCTYPE\n\na",
            "<![CDATA[\n\na",
            "- a\n\n  ```sh\n  ls",
            "> ```sh\n> ls",
            "- a\n- ",
            "[^1]: A note.",
            "a[^1]\n\n[^1]: A note.\n\n    More of it.",
            "| a |\n| --- |\n| b |",
            "Title\n---",
            "a\n\n***",
            "",
        ] {
            let closed = Prose::new(text).closed();
            assert_eq!(Prose::open(&closed), None, "{text:?}: {closed:?}");
            assert!(closed.starts_with(text), "{text:?}: {closed:?}");
        }
        let text = "Ends.\n\n```sh\nls\n```";
        assert_eq!(Prose::new(text).closed(), text);
        assert_eq!(
            Prose::new("```grapharch-content\n{}\n```").closed(),
            "```json\n{}\n```"
        );
    }

    #[test]
    fn a_paragraph_ends_where_a_reader_sees_it_end() {
        let words = |text: &str| -> Vec<String> {
            Prose::new(text)
                .paragraphs()
                .into_iter()
                .map(|paragraph| paragraph.words)
                .collect()
        };
        assert_eq!(
            words("One *a* `b_c` \\_d\ne.\n```sh\nx\n\ny\n```\nTwo."),
            ["One a b_c _d e.", "Two."]
        );
        assert_eq!(words("One.\n<!-- a\n\nb -->\n\nTwo."), [
            "One.", "Two."
        ]);
        assert!(words("One\n---\n\n- a\n\n  b\n\n> c").is_empty());
    }

    #[test]
    fn a_link_keeps_the_destination_that_is_defined_elsewhere() {
        let text = "See [the *tides*][t], [t] and [a](b.md).\n\n[t]: \
                    <https://tides.example/a b> \"High \\\"water\\\"\"";
        let paragraph = Prose::new(text).paragraphs().remove(0);
        assert_eq!(
            paragraph.markdown,
            "See [the *tides*](<https://tides.example/a b> \"High \
             \\\"water\\\"\"), [t](<https://tides.example/a b> \"High \
             \\\"water\\\"\") and [a](b.md)."
        );
    }
}
