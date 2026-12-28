//! Markdown written from the graph's texts.
use {
    super::prose::Prose,
    anyhow::Result,
    grapharch_core::{
        markdown::options,
        measure::{Measure, Values},
        plain_text::PlainText,
        source_link::SourceLinks,
    },
    grapharch_documentor_support::{
        description,
        object_pages::{address, routes::relative},
    },
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    std::{collections::BTreeMap, ops::Range},
};

pub(super) fn cell(text: &str) -> String { PlainText::new(text).cell() }

/// The first paragraph of a plain description, for a table cell.
pub(super) fn summary(text: &str) -> String { shortened(text, 240) }

/// The first paragraph of a plain description, cut between words when it has
/// more than `longest` characters.
pub(super) fn shortened(text: &str, longest: usize) -> String {
    let (words, cut) = first_words(text, longest);
    let mut words = cell(&words);
    if cut {
        // An end of a sentence before the ellipsis reads as a mistake.
        words.truncate(words.trim_end_matches(['.', ',', ';', ':']).len());
        words.push('…');
    }
    words
}

/// The words of the first paragraph of a plain text, at most `longest`
/// characters of them, and whether it has more.
pub(super) fn first_words(text: &str, longest: usize) -> (String, bool) {
    let first = text
        .trim()
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>() // bounded: one literal.
        .join(" ");
    if first.chars().count() <= longest {
        return (first, false);
    }
    let mut short: String = first.chars().take(longest).collect();
    short.truncate(short.rfind(' ').unwrap_or(short.len()));
    (short, true)
}

/// The words of the first paragraph of a Markdown text that has any.
pub(super) fn paragraph(text: &str) -> Option<String> {
    let text = dedented(text);
    let mut words = String::new();
    let mut inside = false;
    for event in Parser::new_ext(&text, options()) {
        match event {
            Event::Start(Tag::Paragraph) => inside = true,
            Event::End(TagEnd::Paragraph) => {
                if !words.trim().is_empty() {
                    return Some(words);
                }
                inside = false;
            },
            Event::Text(part) | Event::Code(part) if inside => {
                words.push_str(&part)
            },
            Event::SoftBreak | Event::HardBreak if inside => words.push(' '),
            _ => {},
        }
    }
    None
}

/// A fenced code block that no line of `text` can close.
pub(super) fn fenced(language: &str, text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(2);
    let fence = "`".repeat(longest + 1);
    format!(
        "{fence}{language}\n{}\n{fence}\n",
        text.trim_end()
    )
}

pub(super) fn code(text: &str) -> String {
    let fence = "`"
        .repeat(text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
    format!(
        "{fence} {} {fence}",
        text.replace(['\r', '\n', '|'], " ")
    )
}

/// The words of `measure`, which a renderer can draw as a bar.
pub(super) fn measure(measure: &Measure) -> String {
    format!(
        "[{}]({})",
        cell(&measure.to_string()),
        measure.destination()
    )
}

/// The values of a cell by which readers can choose its row.
pub(super) fn values(values: &Values) -> String {
    format!("[]({})", values.destination())
}

/// `text` without the indentation all its lines share. A triple-quoted
/// literal is indented like the RDF around it; that indentation is the
/// file's layout, not a Markdown code block.
pub(super) fn dedented(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\t', "    ");
    let indent = |line: &str| line.len() - line.trim_start_matches(' ').len();
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    let shared = lines
        .clone()
        .filter(|line| !line.trim().is_empty())
        .map(indent)
        .min()
        .unwrap_or(0);
    let mut output = String::from(first.trim_start());
    for line in lines {
        output.push('\n');
        output.push_str(line.get(shared..).unwrap_or_default());
    }
    output.trim().to_owned()
}

/// Where a relative link of an embedded document leads.
pub(super) struct LinkTargets<'a> {
    /// The website-relative source path of each page, by the path of the
    /// repository file it shows.
    // bounded: one per collected file.
    pub(super) pages: &'a BTreeMap<String, String>,
    pub(super) links: Option<&'a SourceLinks>,
}

/// Embedded Markdown and the relative links in it that lead nowhere.
pub(super) struct Embedded {
    pub(super) markdown: String,
    // bounded: one document's links.
    pub(super) lost:     Vec<String>,
}

impl LinkTargets<'_> {
    /// `text`, written in the repository file or directory at `source`, as
    /// Markdown for the page at `route`, its headings at `level` and below,
    /// and every block of it closed.
    pub(super) fn embed(
        &self,
        text: &str,
        source: Option<&str>,
        route: &str,
        level: usize,
    ) -> Result<Embedded> {
        let text = dedented(text);
        let mut lost = Vec::new(); // bounded: one document's links.
        let mut edits: Vec<(Range<usize>, String)> = Vec::new(); // bounded: one document's links.
        // bounded: Markdown nesting.
        let mut open: Vec<(Range<usize>, Option<Range<usize>>, String)> =
            Vec::new();
        for (event, range) in
            Parser::new_ext(&text, options()).into_offset_iter()
        {
            match event {
                Event::Start(
                    Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. },
                ) => open.push((range, None, dest_url.into_string())),
                Event::End(TagEnd::Link | TagEnd::Image) => {
                    if let Some((whole, inner, destination)) = open.pop() {
                        // An image inside a link stays part of that link.
                        if let Some((_, outer, _)) = open.last_mut() {
                            extend(outer, &whole);
                        }
                        if !relative_path(&destination) {
                            continue;
                        }
                        let label = inner
                            .and_then(|inner| text.get(inner))
                            .unwrap_or(&destination)
                            .to_owned();
                        let edit =
                            match self.resolve(&destination, source, route) {
                                Some(target) => {
                                    format!(
                                        "[{label}]({})",
                                        address::destination(&target)
                                    )
                                },
                                None => {
                                    lost.push(destination);
                                    label
                                },
                            };
                        edits.retain(|(range, _)| {
                            range.start < whole.start || range.end > whole.end
                        });
                        edits.push((whole, edit));
                    }
                },
                _ => {
                    if let Some((_, inner, _)) = open.last_mut() {
                        extend(inner, &range);
                    }
                },
            }
        }
        let mut output = text.clone();
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        for (range, replacement) in edits {
            output.replace_range(range, &replacement);
        }
        Ok(Embedded {
            markdown: Prose::new(
                &description::nested(&output, level)
                    .unwrap_or_else(|_| flattened(&output, level)),
            )
            .closed(),
            lost,
        })
    }

    fn resolve(
        &self,
        destination: &str,
        source: Option<&str>,
        route: &str,
    ) -> Option<String> {
        let source = source?;
        let (path, fragment) = destination
            .split_once('#')
            .map_or((destination, ""), |(path, fragment)| {
                (path, fragment)
            });
        let mut parts: Vec<&str> = source.split('/').collect(); // bounded: one path.
        parts.pop();
        for part in path.split('/') {
            match part {
                "" | "." => {},
                ".." => {
                    parts.pop()?;
                },
                part => parts.push(part),
            }
        }
        let file = parts.join("/");
        if let Some(page) = self.pages.get(&file) {
            return Some(relative(route, page));
        }
        let mut href = self.links?.href("", &file).ok()?;
        if !fragment.is_empty() {
            href.push('#');
            href.push_str(fragment);
        }
        Some(href)
    }
}

fn extend(range: &mut Option<Range<usize>>, by: &Range<usize>) {
    *range = Some(match range.take() {
        Some(known) => known.start.min(by.start)..known.end.max(by.end),
        None => by.clone(),
    });
}

/// Whether a link destination is a path relative to its document.
fn relative_path(destination: &str) -> bool {
    !destination.is_empty() &&
        !destination.starts_with(['#', '/', '?']) &&
        !destination
            .split(['/', '#', '?'])
            .next()
            .is_some_and(|head| head.contains(':'))
}

/// Headings too deep to nest become bold lines.
fn flattened(text: &str, level: usize) -> String {
    let mut output = text.to_owned();
    let headings: Vec<_> = Parser::new_ext(text, options())
        .into_offset_iter()
        .filter_map(|(event, range)| {
            matches!(event, Event::Start(Tag::Heading { .. })).then_some(range)
        })
        .collect(); // bounded: one document.
    for range in headings.into_iter().rev() {
        let title = text[range.clone()]
            .trim_start_matches(['#', ' '])
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        output.replace_range(
            range,
            &format!("{} {title}\n", "#".repeat(level.min(6))),
        );
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_paragraph_is_its_words_alone() {
        assert_eq!(
            super::paragraph(
                "    # Berths\n\n    Keeps **every [berth](x.md)** in\n    \
                 `view`.\n\n    More."
            )
            .as_deref(),
            Some("Keeps every berth in view.")
        );
        assert_eq!(super::paragraph("# Only a title"), None);
    }

    #[test]
    fn a_cut_text_ends_in_an_ellipsis_alone() {
        assert_eq!(
            shortened("Keeps berths. And more.", 14),
            "Keeps berths…"
        );
        assert_eq!(shortened("Keeps berths.", 14), "Keeps berths.");
    }

    #[test]
    fn shared_indentation_is_layout_but_nested_code_stays_code() {
        assert_eq!(
            dedented("\n    One **line**.\n\n        code\n\n    - item\n    "),
            "One **line**.\n\n    code\n\n- item"
        );
        assert_eq!(
            dedented("First.\n  Second.\n  Third."),
            "First.\nSecond.\nThird."
        );
        assert_eq!(dedented(""), "");
    }

    #[test]
    fn relative_links_follow_the_file_they_name() -> Result<()> {
        let pages = BTreeMap::from([(
            "quay/north/README.md".to_owned(),
            "uc/area/north/index.md".to_owned(),
        )]);
        let targets = LinkTargets { pages: &pages, links: None };
        let embedded = targets.embed(
            "# Quay\n\nSee [the *north* side](north/README.md#plan), \
             [a map](map.png), ![crane](img/crane.png) and \
             [elsewhere](https://quay.example/).",
            Some("quay/README.md"),
            "uc/area/quay/",
            3,
        )?;
        assert_eq!(
            embedded.markdown,
            "### Quay\n\nSee [the *north* side](../north/index.md), a map, \
             crane and [elsewhere](https://quay.example/)."
        );
        assert_eq!(embedded.lost, ["map.png", "img/crane.png"]);
        Ok(())
    }
}
