//! The parts of a page that are prose: no code, address, markup or formula.
use {
    super::formulas,
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    std::ops::Range,
};

/// A piece of prose without other Markdown in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Run {
    pub(super) range:  Range<usize>,
    /// The innermost emphasis, link or block around it.
    pub(super) inside: usize,
    /// The paragraph, heading or cell that it is a part of.
    pub(super) leaf:   usize,
}

pub(super) struct Prose<'a> {
    pub(super) source:  &'a str,
    // bounded: one page.
    pub(super) runs:    Vec<Run>,
    /// Text between two tildes on each side.
    // bounded: as above.
    pub(super) removed: Vec<Range<usize>>,
    /// Headings.
    // bounded: as above.
    pub(super) titles: Vec<Range<usize>>,
}

impl<'a> Prose<'a> {
    pub(super) fn read(source: &'a str) -> Self {
        let mut prose = Self {
            source,
            runs: Vec::new(),
            removed: Vec::new(),
            titles: Vec::new(),
        };
        // bounded: the nesting of one page.
        let mut inside = vec![0];
        let (mut next, mut leaf, mut literal) = (0, 0, 0usize);
        // Whether `<a href="…">` is open. Its text is that of a link.
        let mut in_link = false;
        for (event, range) in
            Parser::new_ext(source, grapharch_core::markdown::options())
                .into_offset_iter()
        {
            let single = Self::single_tilde(source, &range);
            match event {
                Event::Start(tag) => {
                    if !Self::is_inline(&tag.to_end()) {
                        leaf += 1;
                        in_link = false;
                    }
                    if Self::is_literal(&tag.to_end()) {
                        literal += 1;
                    }
                    if matches!(tag, Tag::Heading { .. }) {
                        prose.titles.push(range.clone());
                    }
                    if matches!(tag, Tag::Strikethrough) && literal == 0 {
                        // `H~2~O` looks like text that is struck through.
                        if single {
                            prose.push(
                                range.start..range.start + 1,
                                &inside,
                                leaf,
                            );
                            inside.push(*inside.last().unwrap_or(&0));
                            continue;
                        }
                        prose.removed.push(range);
                    }
                    next += 1;
                    inside.push(next);
                },
                Event::End(tag) => {
                    inside.pop();
                    if !Self::is_inline(&tag) {
                        leaf += 1;
                    }
                    if Self::is_literal(&tag) {
                        literal = literal.saturating_sub(1);
                    }
                    if matches!(tag, TagEnd::Strikethrough) &&
                        literal == 0 &&
                        single
                    {
                        prose.push(range.end - 1..range.end, &inside, leaf);
                    }
                },
                Event::InlineHtml(tag) => {
                    let tag = tag.to_ascii_lowercase();
                    if tag.starts_with("<a ") || tag.starts_with("<a\n") {
                        in_link = true;
                    } else if tag.starts_with("</a") {
                        in_link = false;
                    }
                },
                Event::Text(_) if literal == 0 && !in_link => {
                    prose.push(range, &inside, leaf);
                },
                _ => {},
            }
        }
        let formulas = formulas::ranges(&prose);
        prose.without(formulas);
        prose
    }

    fn single_tilde(source: &str, range: &Range<usize>) -> bool {
        let text = &source[range.clone()];
        text.len() > 2 &&
            text.starts_with('~') &&
            text.ends_with('~') &&
            !text.starts_with("~~")
    }

    fn is_inline(tag: &TagEnd) -> bool {
        matches!(
            tag,
            TagEnd::Emphasis |
                TagEnd::Strong |
                TagEnd::Strikethrough |
                TagEnd::Link |
                TagEnd::Image
        )
    }

    fn is_literal(tag: &TagEnd) -> bool {
        matches!(
            tag,
            TagEnd::CodeBlock |
                TagEnd::Link |
                TagEnd::Image |
                TagEnd::HtmlBlock |
                TagEnd::MetadataBlock(_)
        )
    }

    fn push(&mut self, range: Range<usize>, inside: &[usize], leaf: usize) {
        // The definition of an abbreviation is read by its own step.
        let line = self.source[..range.start]
            .rfind('\n')
            .map_or(0, |at| at + 1);
        if self.source[line..].starts_with("*[") &&
            self.source[line..]
                .lines()
                .next()
                .is_some_and(|line| line.contains("]:"))
        {
            return;
        }
        let inside = inside.last().copied().unwrap_or(0);
        if let Some(last) = self.runs.last_mut() &&
            last.range.end == range.start &&
            last.inside == inside &&
            last.leaf == leaf
        {
            last.range.end = range.end;
            return;
        }
        self.runs.push(Run { range, inside, leaf });
    }

    /// Take `ranges`, which are in order, out of the prose.
    pub(super) fn without(
        &mut self,
        ranges: impl IntoIterator<Item = Range<usize>>,
    ) {
        let mut ranges: Vec<_> = ranges.into_iter().collect(); // bounded: one page.
        if ranges.is_empty() {
            return;
        }
        ranges.sort_by_key(|range| range.start);
        let mut first = 0;
        let mut runs = Vec::with_capacity(self.runs.len()); // bounded: one page.
        for run in std::mem::take(&mut self.runs) {
            while first < ranges.len() && ranges[first].end <= run.range.start {
                first += 1;
            }
            let mut start = run.range.start;
            for range in &ranges[first..] {
                if range.start >= run.range.end {
                    break;
                }
                if range.start > start {
                    runs.push(Run { range: start..range.start, ..run.clone() });
                }
                start = start.max(range.end);
            }
            if start < run.range.end {
                runs.push(Run { range: start..run.range.end, ..run });
            }
        }
        self.runs = runs;
    }

    pub(super) fn text(&self, run: &Run) -> &'a str {
        &self.source[run.range.clone()]
    }

    /// The character before `at`.
    pub(super) fn before(&self, at: usize) -> Option<char> {
        self.source[..at].chars().next_back()
    }

    /// The character at `at`.
    pub(super) fn after(&self, at: usize) -> Option<char> {
        self.source[at..].chars().next()
    }
}
