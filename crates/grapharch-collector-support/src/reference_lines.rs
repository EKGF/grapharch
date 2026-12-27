//! The lines of a page's file that have its links. Collection rewrites the
//! Markdown of a page, so a line is found in the text as its author wrote it.
use {
    grapharch_core::{
        markdown::options,
        page::PageFormat,
        reference::ReferenceForm,
    },
    pulldown_cmark::{Event, Parser, Tag},
    std::{collections::HashMap, path::Path},
};

/// The text of a page as its author wrote it.
pub(crate) struct AuthoredText<'a> {
    text:  &'a str,
    /// Where each link and image of plain Markdown starts first.
    // bounded: the links of one capped file.
    links: HashMap<String, usize>,
}

impl<'a> AuthoredText<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let mut links = HashMap::new(); // bounded: as the field.
        for (event, range) in
            Parser::new_ext(text, options()).into_offset_iter()
        {
            if let Event::Start(
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. },
            ) = event
            {
                links
                    .entry(dest_url.trim().to_owned())
                    .or_insert(range.start);
            }
        }
        Self { text, links }
    }

    /// The one-based line that has the first link to `reference`; `None` for
    /// a link that the page has from somewhere else, such as an included file.
    pub(crate) fn line(&self, reference: &str) -> Option<u32> {
        let start = self
            .links
            .get(reference)
            .copied()
            .or_else(|| self.written(reference))?;
        let before = self.text[..start].matches('\n').count();
        u32::try_from(before + 1).ok()
    }

    /// Where `reference` is written as the whole destination of a link: in
    /// HTML, in a component, or in a block that is no Markdown yet. A bare word
    /// counts only when nothing else is found, as in an `!include` line.
    fn written(&self, reference: &str) -> Option<usize> {
        let find = |opens: fn(char) -> bool| {
            self.text
                .match_indices(reference)
                .map(|(start, _)| start)
                .find(|start| {
                    let end = start + reference.len();
                    self.text[..*start]
                        .chars()
                        .next_back()
                        .is_some_and(opens) &&
                        self.text[end..].chars().next().is_none_or(|next| {
                            next.is_whitespace() || ")>\"',".contains(next)
                        })
                })
        };
        find(|before| "(<\"'".contains(before)).or_else(|| {
            find(|before| before.is_whitespace() || "=,".contains(before))
        })
    }
}

/// Whether a build can report `reference`, so that its line is of use.
/// `exists` tells whether the repository has the file that it names, if any.
pub(crate) fn can_fail(reference: &str, exists: Option<bool>) -> bool {
    match ReferenceForm::parse(reference) {
        ReferenceForm::Contact(_) => false,
        // An existing page without a heading is found.
        ReferenceForm::Relative { path, fragment: None } => {
            exists != Some(true) || PageFormat::of(Path::new(&path)).is_none()
        },
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::{AuthoredText, can_fail};

    #[test]
    fn a_link_is_found_where_it_is_written() {
        let text = AuthoredText::new(
            "---\ntitle: a.md card.png\n---\n`(b.md)` \
             data.md\n[b](b.md)\n\n!!! note\n    See [a](a.md)\n<a \
             href=\"c.md\">c</a> c.md#x\n[d][e]\n\n[e]: d.md\n",
        );
        for (reference, line) in [
            ("b.md", Some(5)),
            ("a.md", Some(8)),
            ("c.md", Some(9)),
            ("d.md", Some(10)),
            ("card.png", Some(2)),
            ("ta.md", None),
            ("e.md", None),
        ] {
            assert_eq!(text.line(reference), line, "{reference}");
        }
    }

    #[test]
    fn only_a_link_that_can_fail_needs_a_line() {
        for (reference, exists, expected) in [
            ("quay.md", Some(true), false),
            ("quay.md", Some(false), true),
            ("quay.md#deep", Some(true), true),
            ("quay.txt", Some(true), true),
            ("../../quay.md", None, true),
            ("https://example.org/", None, true),
            ("mailto:quay@example.org", None, false),
        ] {
            assert_eq!(
                can_fail(reference, exists),
                expected,
                "{reference}"
            );
        }
    }
}
