//! Authored Markdown among generated content: nothing it opens reaches what
//! follows it.
use {
    super::text::fenced,
    grapharch_core::{content_blocks::LANGUAGE, markdown::options},
    pulldown_cmark::{CodeBlockKind, Event, OffsetIter, Parser, Tag},
};

/// A paragraph that shows whether what is before it has ended.
const AFTER: &str = "grapharch-after-this";

/// Authored Markdown, without the indentation of its source.
#[derive(Clone, Copy)]
pub(super) struct Prose<'a>(&'a str);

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
}
