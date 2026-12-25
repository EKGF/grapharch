//! Source annotation literals are plain text, not Markdown. Their indentation
//! and line wrapping are source formatting; blank lines separate paragraphs.
use super::{line_layout::laid_out, markdown_escape::escape};

/// One plain-text source literal, rendered as inert Markdown.
#[derive(Clone, Copy)]
pub struct PlainText<'a>(&'a str);

impl<'a> PlainText<'a> {
    pub fn new(text: &'a str) -> Self { Self(text) }

    /// Source paragraphs, separated by lines that hold only whitespace.
    pub fn paragraphs(self) -> impl Iterator<Item = Vec<&'a str>> {
        let mut paragraphs = Vec::new(); // bounded: the caller's literal budget.
        let mut current = Vec::new();
        for line in self.0.lines() {
            if line.trim().is_empty() {
                if !current.is_empty() {
                    paragraphs.push(std::mem::take(&mut current));
                }
            } else {
                current.push(line);
            }
        }
        if !current.is_empty() {
            paragraphs.push(current);
        }
        paragraphs.into_iter()
    }

    /// One line of inert Markdown, safe inside a table cell.
    pub fn cell(self) -> String { escape(self.0) }

    /// Flowing prose: each paragraph's whitespace is normalised, so tab
    /// indentation never becomes a Markdown code block.
    pub fn prose(self) -> String {
        self.paragraphs()
            .map(|lines| escape(&lines.join(" ")))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// A note as its author laid it out: lists and other short lines keep
    /// their lines and indentation, and text that was wrapped flows.
    pub fn laid_out(self) -> String { laid_out(self.0) }

    /// Line-structured text, such as a list of copyright statements followed
    /// by a licence: every source line keeps its own line, without its
    /// indentation.
    pub fn lines(self) -> String {
        self.paragraphs()
            .map(|lines| {
                lines
                    .into_iter()
                    .map(escape)
                    .collect::<Vec<_>>()
                    .join("\\\n")
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::PlainText;

    #[test]
    fn indented_source_paragraphs_stay_prose() {
        let text =
            "\t\tFirst line\r\n\t\tcontinues *here*.\r\n\t\t\r\n\t\tSecond.";
        assert_eq!(
            PlainText::new(text).prose(),
            "First line continues \\*here\\*.\n\nSecond."
        );
        assert_eq!(
            PlainText::new(text).lines(),
            "First line\\\ncontinues \\*here\\*.\n\nSecond."
        );
    }
}
