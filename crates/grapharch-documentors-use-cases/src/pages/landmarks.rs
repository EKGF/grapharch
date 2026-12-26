//! The places of a page that links can lead to.
use {
    grapharch_core::{
        anchor,
        markdown::{
            heading_ids::{HeadingIds, HeadingRule},
            options,
        },
    },
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    std::{collections::BTreeSet, ops::Range},
};

/// The names of the headings and the explicit anchors of one page.
// bounded: one page.
pub(super) struct Landmarks(BTreeSet<String>);

impl Landmarks {
    pub(super) fn of(markdown: &str) -> Self {
        let mut names = BTreeSet::new(); // bounded: one page.
        let mut ids = HeadingIds::default();
        let mut heading: Option<String> = None;
        for event in Parser::new_ext(markdown, options()) {
            match event {
                Event::Start(Tag::Heading { .. }) => {
                    heading = Some(String::new());
                },
                Event::End(TagEnd::Heading(_)) => {
                    if let Some(title) = heading.take() {
                        names.insert(ids.next(&title, HeadingRule::Collapsed));
                    }
                },
                Event::Text(text) | Event::Code(text) => {
                    if let Some(title) = &mut heading {
                        title.push_str(&text);
                    }
                },
                Event::Start(Tag::Link { dest_url, .. }) => {
                    names.extend(anchor::label(&dest_url).map(str::to_owned));
                },
                _ => {},
            }
        }
        Self(names)
    }

    /// `rest`, which is what is left of a page with these landmarks, with
    /// only the words of each link to one that it no longer has.
    pub(super) fn without_dead_links(&self, rest: String) -> String {
        if !rest.contains("](#") {
            return rest;
        }
        let kept = Self::of(&rest);
        let dead = |destination: &str| {
            destination.strip_prefix('#').is_some_and(|name| {
                self.0.contains(name) && !kept.0.contains(name)
            })
        };
        // The dead links, each with the part of it that has its words.
        let mut links: Vec<(Range<usize>, Range<usize>)> = Vec::new(); // bounded: one page.
        let mut open: Option<(Range<usize>, Range<usize>)> = None;
        for (event, range) in
            Parser::new_ext(&rest, options()).into_offset_iter()
        {
            match event {
                Event::Start(Tag::Link { dest_url, .. }) if dead(&dest_url) => {
                    open = Some((range.clone(), range.start..range.start));
                },
                Event::End(TagEnd::Link) => links.extend(open.take()),
                _ => {
                    if let Some((link, words)) = &mut open {
                        if words.start == link.start {
                            words.start = range.start;
                        }
                        words.end = words.end.max(range.end);
                    }
                },
            }
        }
        let mut text = rest.clone();
        for (link, words) in links.into_iter().rev() {
            text.replace_range(link, &rest[words]);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_what_was_left_out_is_only_its_words() {
        let start = "## Plan\n\n[and **3** more](#cranes), [all](#tides), \
                     [the plan](#plan), [nowhere](#nowhere) and \
                     [elsewhere](x.md#tides).\n";
        let page =
            format!("{start}\n### Tides\n\n[](urn:grapharch:anchor:cranes)\n");
        let landmarks = Landmarks::of(&page);
        assert_eq!(
            landmarks.without_dead_links(start.to_owned()),
            "## Plan\n\nand **3** more, all, [the plan](#plan), \
             [nowhere](#nowhere) and [elsewhere](x.md#tides).\n"
        );
        assert_eq!(landmarks.without_dead_links(page.clone()), page);
    }
}
