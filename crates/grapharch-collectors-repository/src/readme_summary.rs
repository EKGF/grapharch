//! The summary a README opens with: its first prose paragraph, the last
//! source of a project description after the manifests and the forge.
use {
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    std::path::Path,
};

/// README file names, in the order they are tried at the repository root.
const README: [&str; 3] = ["README.md", "readme.md", "Readme.md"];
/// Most README bytes read for the summary.
const MAX_README: u64 = 256 * 1024;
/// A longer paragraph is summarized by its first sentence.
const MAX_SUMMARY: usize = 280;

/// One line of plain text summarizing a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadmeSummary(String);

impl ReadmeSummary {
    /// The summary of the README at `root`, if there is one with prose.
    pub(crate) async fn read(
        root: &Path,
    ) -> Result<Option<Self>, async_fs_io::FsError> {
        for name in README {
            let path = root.join(name);
            let metadata = match async_fs_io::metadata(&path).await {
                Ok(metadata) => metadata,
                Err(error)
                    if error.kind() == Some(std::io::ErrorKind::NotFound) =>
                {
                    continue
                },
                Err(error) => return Err(error),
            };
            if !metadata.is_file() || metadata.len() > MAX_README {
                return Ok(None);
            }
            let source =
                async_fs_io::read_string_bounded(&path, MAX_README as usize)
                    .await?;
            return Ok(Self::of(&source));
        }
        Ok(None)
    }

    /// The first paragraph with text of its own: one that is not only
    /// images, such as a row of badges, or only links.
    pub(crate) fn of(markdown: &str) -> Option<Self> {
        let mut paragraph: Option<(String, bool)> = None;
        let mut link_depth = 0usize;
        for event in Parser::new(markdown) {
            match (event, &mut paragraph) {
                (Event::Start(Tag::Paragraph), None) => {
                    paragraph = Some((String::new(), false));
                },
                (Event::Start(Tag::Image { .. }), Some((_, images))) => {
                    *images = true;
                },
                (Event::Start(Tag::Link { .. }), Some(_)) => link_depth += 1,
                (Event::End(TagEnd::Link), Some(_)) => {
                    link_depth = link_depth.saturating_sub(1)
                },
                (
                    Event::Text(text) | Event::Code(text),
                    Some((summary, false)),
                ) => {
                    if link_depth == 0 && !text.trim().is_empty() {
                        summary.push('\u{0}');
                    }
                    summary.push_str(&text);
                },
                (Event::SoftBreak | Event::HardBreak, Some((summary, _))) => {
                    summary.push(' ')
                },
                (Event::End(TagEnd::Paragraph), Some(_)) => {
                    let (summary, images) = paragraph.take().unwrap();
                    // Text outside links marks a paragraph of prose.
                    if !images && summary.contains('\u{0}') {
                        return Some(Self::shorten(
                            &summary.replace('\u{0}', ""),
                        ));
                    }
                },
                _ => {},
            }
        }
        None
    }

    fn shorten(paragraph: &str) -> Self {
        let paragraph =
            paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
        if paragraph.chars().count() <= MAX_SUMMARY {
            return Self(paragraph);
        }
        let sentence = paragraph
            .match_indices(". ")
            .map(|(end, _)| &paragraph[..=end])
            .next()
            .unwrap_or(&paragraph);
        Self(sentence.to_owned())
    }

    pub(crate) fn as_str(&self) -> &str { &self.0 }
}

#[cfg(test)]
mod tests {
    use super::ReadmeSummary;

    fn summary(markdown: &str) -> Option<String> {
        ReadmeSummary::of(markdown).map(|summary| summary.as_str().to_owned())
    }

    #[test]
    fn the_summary_skips_the_title_badges_and_link_only_paragraphs() {
        assert_eq!(
            summary(
                "# dotenvage\n\n[![Crates.io](https://img.shields.io/a.svg)](https://crates.io/)\n\
                 [![npm](https://img.shields.io/b.svg)](https://npmjs.com/)\n\n\
                 [Documentation](https://docs.rs/)\n\n\
                 Dotenv with age encryption: encrypt/decrypt secrets in\n`.env` files.\n\n\
                 More text.\n"
            )
            .as_deref(),
            Some("Dotenv with age encryption: encrypt/decrypt secrets in .env files.")
        );
    }

    #[test]
    fn a_readme_without_prose_has_no_summary() {
        assert_eq!(summary("# Title\n\n## Usage\n"), None);
    }

    #[test]
    fn a_long_opening_paragraph_is_summarized_by_its_first_sentence() {
        let long = format!("Short first sentence. {}", "word ".repeat(80));
        assert_eq!(
            summary(&long).as_deref(),
            Some("Short first sentence.")
        );
    }
}
