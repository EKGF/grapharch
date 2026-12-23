//! The sentence in which the author of a story told it, "As a …, I want …".
use {
    super::{
        contents::outcomes,
        facts::Facts,
        routes::relative,
        site::Site,
        text::{cell, dedented},
        vocabulary::STORY_PERSONA,
    },
    grapharch_core::markdown::options,
    oxrdf::NamedNode,
    pulldown_cmark::{Event, Parser, Tag},
    std::ops::Range,
};

/// The words of a text without its layout and emphasis.
pub(super) fn plain(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>() // bounded: one paragraph.
        .join(" ")
        .replace(['*', '_'], "")
}

/// Whether a paragraph tells a story: "As a …, I want …".
fn tells(paragraph: &str) -> bool {
    let words = plain(paragraph);
    ["As a ", "As an "]
        .iter()
        .any(|start| words.starts_with(start)) &&
        words.contains("I want ")
}

/// The sentence that the author of a story wrote.
pub(super) struct Told {
    /// Its words, without layout and emphasis.
    pub(super) words:     String,
    /// The paragraph, as it is written.
    pub(super) paragraph: String,
    /// Whether it is Markdown.
    pub(super) markdown:  bool,
}

impl Told {
    /// The first paragraph of the story's descriptions that tells it.
    pub(super) fn of(facts: &Facts, story: &NamedNode) -> Option<Self> {
        facts
            .descriptions(story)
            .map(|text| (dedented(text), false))
            .chain(facts.markdown(story).map(|text| (dedented(text), true)))
            .find_map(|(text, markdown)| {
                Self::paragraphs(&text).find(|text| tells(text)).map(
                    |paragraph| {
                        Self {
                            words: plain(paragraph),
                            paragraph: paragraph.to_owned(),
                            markdown,
                        }
                    },
                )
            })
    }

    fn paragraphs(text: &str) -> impl Iterator<Item = &str> {
        text.split("\n\n").map(str::trim)
    }

    /// `text` without the paragraph that is the sentence.
    pub(super) fn without(&self, text: &str) -> String {
        let text = dedented(text);
        if !Self::paragraphs(&text).any(|part| plain(part) == self.words) {
            return text;
        }
        text.split("\n\n")
            .filter(|part| plain(part) != self.words)
            .collect::<Vec<_>>() // bounded: one text.
            .join("\n\n")
    }
}

/// A label to look for, and where it leads.
struct Name {
    label: String,
    route: String,
}

impl Name {
    /// The names of those of `things` that have a page, as they are written
    /// in Markdown, the longest first.
    fn all<'a>(
        site: &Site<'_>,
        things: impl IntoIterator<Item = &'a NamedNode>,
        route: &str,
    ) -> Vec<Self> {
        let mut names: Vec<Self> = things
            .into_iter()
            .filter_map(|iri| site.object(iri))
            .flat_map(|object| {
                let title = object.title.trim();
                let route =
                    relative(route, &format!("{}index.md", object.route));
                [title.to_owned(), cell(title)]
                    .map(|label| Self { label, route: route.clone() })
            })
            .filter(|name| !name.label.is_empty())
            .collect(); // bounded: one story's facts.
        names.sort_by_key(|name| std::cmp::Reverse(name.label.len()));
        names
    }
}

/// How much of the start of `text` is `label`, whatever its case and the
/// white space between its words.
fn starting(text: &str, label: &str) -> Option<usize> {
    let mut end = 0;
    for (index, word) in label.split_whitespace().enumerate() {
        if index > 0 {
            let rest = text[end..].trim_start();
            if rest.len() == text.len() - end {
                return None;
            }
            end = text.len() - rest.len();
        }
        let mut letters = text[end..].chars();
        for expected in word.chars() {
            let letter = letters.next()?;
            if !letter.to_lowercase().eq(expected.to_lowercase()) {
                return None;
            }
        }
        end = text.len() - letters.as_str().len();
    }
    // The label is not the start of a longer word.
    (end > 0 && !text[end..].starts_with(char::is_alphanumeric)).then_some(end)
}

/// Where `label` first is in `text`, as whole words.
fn found(text: &str, label: &str) -> Option<Range<usize>> {
    let mut before = None;
    for (at, letter) in text.char_indices() {
        if !before.is_some_and(char::is_alphanumeric) &&
            let Some(length) = starting(&text[at..], label)
        {
            return Some(at..at + length);
        }
        before = Some(letter);
    }
    None
}

/// The rest of `text` after what marks emphasis and white space.
fn unmarked(text: &str) -> &str {
    text.trim_start_matches(|c: char| {
        matches!(c, '*' | '_') || c.is_whitespace()
    })
}

/// The Markdown `sentence` in which the persona and the outcomes it names are
/// links: the persona when "As a" is followed by its label alone, an outcome
/// when its label is somewhere after "so that". The words stay as they are.
pub(super) fn linked(
    site: &Site<'_>,
    story: &NamedNode,
    sentence: &str,
    route: &str,
) -> String {
    let personas = Name::all(
        site,
        site.facts.nodes(story, STORY_PERSONA),
        route,
    );
    let aims = Name::all(site, outcomes(site.facts, story), route);
    with_links(sentence, &personas, &aims)
}

fn with_links(sentence: &str, personas: &[Name], aims: &[Name]) -> String {
    // What is a link, an image or code already stays that.
    let taken: Vec<Range<usize>> = Parser::new_ext(sentence, options())
        .into_offset_iter()
        .filter(|(event, _)| {
            matches!(
                event,
                Event::Start(Tag::Link { .. } | Tag::Image { .. }) |
                    Event::Code(_) |
                    Event::InlineHtml(_)
            )
        })
        .map(|(_, range)| range)
        .collect(); // bounded: one paragraph.
    let free = |range: &Range<usize>, links: &[(Range<usize>, &Name)]| {
        !taken
            .iter()
            .chain(links.iter().map(|(link, _)| link))
            .any(|other| range.start < other.end && other.start < range.end)
    };
    // bounded: one story's facts.
    let mut links: Vec<(Range<usize>, &Name)> = Vec::new();
    let opening = unmarked(sentence);
    if let Some(rest) = opening
        .strip_prefix("As an")
        .or_else(|| opening.strip_prefix("As a"))
    {
        let rest = unmarked(rest);
        let at = sentence.len() - rest.len();
        let link = personas.iter().find_map(|name| {
            let length = starting(rest, &name.label)?;
            let next = unmarked(&rest[length..]);
            let next = unmarked(next.strip_prefix(',').unwrap_or(next));
            next.starts_with("I want")
                .then_some((at..at + length, name))
        });
        links.extend(link.filter(|(range, _)| free(range, &links)));
    }
    if let Some(goal) = found(sentence, "so that") {
        for name in aims {
            if let Some(range) = found(&sentence[goal.end..], &name.label) {
                let range = range.start + goal.end..range.end + goal.end;
                if free(&range, &links) {
                    links.push((range, name));
                }
            }
        }
    }
    links.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut linked = sentence.to_owned();
    for (range, name) in links {
        let link = format!("[{}]({})", &sentence[range.clone()], name.route);
        linked.replace_range(range, &link);
    }
    linked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(label: &str, route: &str) -> Name {
        Name { label: label.into(), route: route.into() }
    }

    #[test]
    fn a_told_story_leads_to_its_persona_and_outcome() {
        let personas = [name("Harbour Pilot", "p.md")];
        let aims = [name("Quick departure", "o.md")];
        for (told, expected) in [
            (
                "As a harbour pilot, I want tides, so that I get a quick \
                 departure.",
                "As a [harbour pilot](p.md), I want tides, so that I get a \
                 [quick departure](o.md).",
            ),
            (
                "As a **Harbour\nPilot**, I want tides.",
                "As a **[Harbour\nPilot](p.md)**, I want tides.",
            ),
            // Only the label alone is the persona.
            (
                "As a harbour pilot on duty, I want tides.",
                "As a harbour pilot on duty, I want tides.",
            ),
            (
                "As a new harbour pilot, I want tides.",
                "As a new harbour pilot, I want tides.",
            ),
            // An outcome counts after "so that", and as whole words.
            (
                "As a cook, I want a quick departure, so that I see quick \
                 departures.",
                "As a cook, I want a quick departure, so that I see quick \
                 departures.",
            ),
            // What is a link or code already is left alone.
            (
                "As a [harbour pilot](x.md), I want tides, so that `quick \
                 departure` works.",
                "As a [harbour pilot](x.md), I want tides, so that `quick \
                 departure` works.",
            ),
        ] {
            assert_eq!(with_links(told, &personas, &aims), expected);
        }
    }

    #[test]
    fn the_longest_of_two_names_is_the_link() {
        let aims =
            [name("Safe harbour", "long.md"), name("Harbour", "short.md")];
        assert_eq!(
            with_links("I want it so that a safe harbour is", &[], &aims),
            "I want it so that a [safe harbour](long.md) is"
        );
    }

    #[test]
    fn a_told_story_is_taken_out_of_the_text_around_it() {
        let paragraph = "As a **pilot**,\nI want to see the tides.";
        assert!(tells(paragraph));
        assert!(!tells("As a rule, vessels wait."));
        let told = Told {
            words:     plain(paragraph),
            paragraph: paragraph.into(),
            markdown:  true,
        };
        assert_eq!(
            told.without(&format!("Before.\n\n{paragraph}\n\nAfter.")),
            "Before.\n\nAfter."
        );
        assert_eq!(
            told.without("As a pilot, I want to see the tides."),
            ""
        );
        assert_eq!(told.without("Another text."), "Another text.");
    }
}
