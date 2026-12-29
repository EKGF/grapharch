//! The name that a repository gives itself at the top of its README.
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

/// The longest title that a menu shows, in characters.
const MAX_CHARACTERS: usize = 120;

pub(super) struct ReadmeTitle;

impl ReadmeTitle {
    /// The text of the title that `markdown` starts with. Badges and other
    /// images have none, and a link counts for its text. `None` when the
    /// first heading is no title, is empty or is too long for a name.
    pub(super) fn of(markdown: &str) -> Option<String> {
        let mut text: Option<String> = None;
        let mut images = 0_usize;
        for event in Parser::new(markdown) {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    if level != HeadingLevel::H1 {
                        return None;
                    }
                    text = Some(String::new());
                },
                Event::End(TagEnd::Heading(_)) => break,
                Event::Start(Tag::Image { .. }) => images += 1,
                Event::End(TagEnd::Image) => {
                    images = images.saturating_sub(1);
                },
                Event::Text(part) | Event::Code(part) if images == 0 => {
                    if let Some(text) = &mut text {
                        text.push_str(&part);
                    }
                },
                Event::SoftBreak | Event::HardBreak => {
                    if let Some(text) = &mut text {
                        text.push(' ');
                    }
                },
                _ => {},
            }
        }
        // bounded: the words of one heading.
        let title = text?.split_whitespace().collect::<Vec<_>>().join(" ");
        (!title.is_empty() && title.chars().count() <= MAX_CHARACTERS)
            .then_some(title)
    }
}

#[cfg(test)]
mod tests {
    use super::ReadmeTitle;

    #[test]
    fn the_first_heading_names_the_repository() {
        for (markdown, title) in [
            (
                "# Harbour ontology\n\nText.\n\n# Other\n",
                Some("Harbour ontology"),
            ),
            ("Harbour\n=======\n", Some("Harbour")),
            (
                "[![CI](a.svg)](b)\n\n# The `quay` tool\n",
                Some("The quay tool"),
            ),
            (
                "# [Harbour](https://example.org) ![logo](l.png) \
                 [![CI](a.svg)](b)\n",
                Some("Harbour"),
            ),
            ("# Quays & *cranes*\n", Some("Quays & cranes")),
            ("# ![logo](l.png)\n\n# Later\n", None),
            ("## Install\n\n# Harbour\n", None),
            ("```\n# comment\n```\n", None),
            ("Only text.\n", None),
            ("", None),
        ] {
            assert_eq!(
                ReadmeTitle::of(markdown).as_deref(),
                title,
                "{markdown}"
            );
        }
        assert_eq!(
            ReadmeTitle::of(&format!("# {}\n", "a ".repeat(200))),
            None
        );
    }
}
