//! The notations of one page.
use {
    super::{
        MarkdownNotation,
        critic::Critic,
        definitions,
        details,
        emoji::Emojis,
        headings,
        keys::Keys,
        links::BareLinks,
        marks::{Mark, Marks},
        prose::Prose,
        scripts::Scripts,
    },
    anyhow::{Result, ensure},
    std::ops::Range,
};

/// The replacement of a part of the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub(super) range: Range<usize>,
    pub(super) text:  String,
}

impl Edit {
    pub(super) fn new(range: Range<usize>, text: impl Into<String>) -> Self {
        Self { range, text: text.into() }
    }

    /// `source` with `edits`. Of edits that overlap, the first given counts.
    pub(super) fn apply(source: &str, edits: Vec<Self>) -> String {
        let mut kept: Vec<Self> = Vec::with_capacity(edits.len()); // bounded: the page.
        let mut taken = std::collections::BTreeMap::<usize, usize>::new(); // bounded: `edits`.
        for edit in edits {
            let before = taken.range(..edit.range.end).next_back();
            if before.is_none_or(|(_, end)| *end <= edit.range.start) {
                taken.insert(edit.range.start, edit.range.end);
                kept.push(edit);
            }
        }
        kept.sort_by_key(|edit| edit.range.start);
        let mut output = String::with_capacity(source.len());
        let mut copied = 0;
        for edit in kept {
            output.push_str(&source[copied..edit.range.start]);
            output.push_str(&edit.text);
            copied = edit.range.end;
        }
        output.push_str(&source[copied..]);
        output
    }
}

impl MarkdownNotation {
    /// `body` with its notations as elements and links.
    pub(crate) fn normalize(self, body: &str) -> Result<String> {
        ensure!(
            body.len() <= 1024 * 1024,
            "Markdown notation source exceeds 1 MiB"
        );
        let mut body = details::normalize(body);
        if self.is_extended() {
            body = definitions::normalize(&body);
            body = headings::normalize(&body);
        }
        let mut prose = Prose::read(&body);
        let mut edits = Vec::new(); // bounded: the page.
        let links = BareLinks::edits(&prose);
        prose.without(links.iter().map(|edit| edit.range.clone()));
        edits.extend(links);
        let emojis = Emojis::edits(&prose);
        prose.without(emojis.iter().map(|edit| edit.range.clone()));
        edits.extend(emojis);
        if self.is_extended() {
            let keys = Keys::edits(&prose);
            prose.without(keys.iter().map(|edit| edit.range.clone()));
            edits.extend(keys);
            let critic = Critic::edits(&prose);
            prose.without(critic.iter().map(|edit| edit.range.clone()));
            edits.extend(critic);
            edits.extend(Scripts::edits(&prose));
            for mark in Mark::ALL {
                if mark.counts_in(self) {
                    edits.extend(Marks::edits(&prose, mark));
                }
            }
        }
        Ok(if edits.is_empty() {
            body
        } else {
            Edit::apply(&body, edits)
        })
    }
}
