//! The lines of a plain text: which its author meant, and which only wrap a
//! long line in the source file.
use super::markdown_escape::{escape, line};

/// Shortest line that is long enough to be wrapped.
const WRAPPED: usize = 60;
/// What wrapping by hand leaves empty at the end of a line.
const RAGGED: usize = 10;
/// What may stand before the first line of a literal in its file.
const BEFORE_FIRST: usize = 40;
/// Deepest indentation that is shown.
const DEEPEST: usize = 16;

/// One line of the source, without its indentation.
struct Line<'a> {
    text:   &'a str,
    indent: usize,
}

impl<'a> Line<'a> {
    fn new(source: &'a str) -> Self {
        let text = source.trim();
        let indent = source
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        Self { text, indent }
    }

    fn width(&self) -> usize { self.text.chars().count() }

    /// Whether it starts as an item of a list does.
    fn is_item(&self) -> bool {
        let digits = self
            .text
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start_matches(['.', ')']);
        ["- ", "* ", "+ ", "• ", "– "]
            .iter()
            .any(|mark| self.text.starts_with(mark)) ||
            self.text.starts_with(|c: char| c.is_ascii_digit()) &&
                digits.starts_with(' ') &&
                !self
                    .text
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .starts_with(' ')
    }

    fn first_word(&self) -> usize {
        self.text
            .split_whitespace()
            .next()
            .map_or(0, |word| word.chars().count())
    }
}

/// `text` as inert Markdown with the lines and the indentation it was written
/// with. A line that only goes on where the one before it was full is part
/// of that one.
pub(super) fn laid_out(text: &str) -> String {
    let lines: Vec<Line<'_>> = text.trim().lines().map(Line::new).collect(); // bounded: the caller's literal budget.
    let widest = lines.iter().map(Line::width).max().unwrap_or(0);
    // The first line starts after the quotation marks, not at an indentation.
    let shared = lines
        .iter()
        .skip(1)
        .filter(|line| !line.text.is_empty())
        .map(|line| line.indent)
        .min()
        .unwrap_or(0);
    let mut output = String::new();
    for (index, next) in lines.iter().enumerate() {
        if next.text.is_empty() {
            continue;
        }
        let before = index.checked_sub(1).map(|index| &lines[index]);
        match before {
            None => {},
            Some(before) if before.text.is_empty() => output.push_str("\n\n"),
            Some(before) => {
                let start = if index == 1 { BEFORE_FIRST } else { 0 };
                let full = start + before.width() + 1 + next.first_word();
                if widest >= WRAPPED &&
                    full + RAGGED > widest &&
                    !next.is_item()
                {
                    output.push(' ');
                    output.push_str(&escape(next.text));
                    continue;
                }
                output.push_str("\\\n");
            },
        }
        if index > 0 {
            let indent = (next.indent - shared).min(DEEPEST);
            output.extend(std::iter::repeat_n('\u{a0}', indent));
        }
        output.push_str(&line(&escape(next.text)));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::laid_out;

    #[test]
    fn lines_stay_and_wrapped_text_flows() {
        assert_eq!(
            laid_out("Before:\n    - one\n      - two\n\n    1. three"),
            "Before:\\\n\\- one\\\n\u{a0}\u{a0}\\- two\n\n1\\. three"
        );
        assert_eq!(
            laid_out("Name: quay\nDepth: 12"),
            "Name: quay\\\nDepth: 12"
        );
        let first = "It says what a berth is, and it goes on for as long as";
        let second =
            "it takes to be wrapped at the end of the line by an editor that";
        assert_eq!(
            laid_out(&format!("{first}\n    {second}\n    wraps.")),
            format!("{first} {second} wraps.")
        );
        assert_eq!(laid_out(" \n "), "");
    }
}
