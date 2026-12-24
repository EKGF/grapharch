//! Keeping the Markdown of one page within what a page can hold.
use {
    anyhow::Result,
    grapharch_core::content_blocks::{Boundary, LANGUAGE, Stack},
};

/// Room for the ends of the open containers and for the sentence that says
/// the page was cut.
const REMARK: usize = 1024;

/// The bytes of `text` in the graph, where a page is one statement and some
/// characters are written as two.
pub(super) fn stored(text: &str) -> usize {
    let escaped = |byte: &u8| matches!(byte, b'"' | b'\\' | 0..32 | 127);
    text.len() + text.bytes().filter(|byte| escaped(byte)).count()
}

/// The Markdown of one page.
pub(super) struct PageText {
    pub(super) text: String,
    /// Whether the end was left out.
    pub(super) cut:  bool,
}

/// What a line is, as far as cutting after it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    /// The heading of a table or the rule beneath it, which say nothing
    /// without a row.
    TableHead,
    TableRow,
    Other,
}

impl PageText {
    /// `text`, without its last lines when it takes more than `most` bytes
    /// in the graph.
    /// The cut is between two rows of a table, never inside a code block or
    /// a container that must be whole, and closes the containers around it.
    pub(super) fn within(mut text: String, most: usize) -> Result<Self> {
        if stored(&text) <= most {
            return Ok(Self { text, cut: false })
        }
        let mut end = 0; // The last place where the page can end.
        let mut depth = 0; // The containers that are open there.
        let mut read = 0;
        let mut taken = 0;
        let mut open = Containers::default();
        let mut fence: Option<(&str, bool, usize)> = None;
        let mut before = Line::Other;
        for line in text.split_inclusive('\n') {
            let start = read;
            read += line.len();
            taken += stored(line);
            if taken + REMARK > most {
                break;
            }
            let trimmed = line.trim();
            let ticks = trimmed.len() - trimmed.trim_start_matches('`').len();
            let mut kind = Line::Other;
            match fence {
                Some((mark, boundary, body)) if trimmed == mark => {
                    if boundary {
                        open.step(Boundary::parse(text[body..start].trim())?)?;
                    }
                    fence = None;
                },
                None if ticks >= 3 => {
                    fence = Some((
                        &trimmed[..ticks],
                        &trimmed[ticks..] == LANGUAGE,
                        read,
                    ));
                },
                None if trimmed.starts_with('|') => {
                    let rule = trimmed
                        .chars()
                        .all(|c| matches!(c, '|' | '-' | ':' | ' '));
                    kind = if before == Line::Other || rule {
                        Line::TableHead
                    } else {
                        Line::TableRow
                    };
                },
                _ => {},
            }
            before = kind;
            if fence.is_none() && kind != Line::TableHead && open.can_end() {
                end = read;
                depth = open.depth;
            }
        }
        text.truncate(end);
        for _ in 0..depth {
            text.push_str(&Boundary::End.markdown()?);
        }
        text.push_str("\n\nThe rest does not fit on this page.\n");
        Ok(Self { text, cut: true })
    }
}

/// The containers that are open at one place of a page.
#[derive(Default)]
struct Containers {
    stack: Stack,
    depth: usize,
    /// How many of them, from the first that must be whole, are open.
    whole: usize,
}

impl Containers {
    fn step(&mut self, boundary: Boundary) -> Result<()> {
        let ends = matches!(boundary, Boundary::End);
        let whole = matches!(
            boundary,
            Boundary::Table { .. } |
                Boundary::TableFigure { .. } |
                Boundary::Figure { .. } |
                Boundary::Alternatives |
                Boundary::CardGroup
        );
        self.stack.step(boundary)?;
        if ends {
            self.depth -= 1;
            self.whole = self.whole.saturating_sub(1);
        } else {
            self.depth += 1;
            if whole || self.whole > 0 {
                self.whole += 1;
            }
        }
        Ok(())
    }

    /// Whether what is open here is complete once it is closed.
    fn can_end(&self) -> bool { self.whole == 0 }
}

#[cfg(test)]
mod tests {
    use {super::*, grapharch_core::content_blocks::Fragments};

    const END: &str = "\n\nThe rest does not fit on this page.\n";

    fn cut(text: String, room: usize) -> String {
        let page = PageText::within(text, REMARK + room).unwrap();
        assert!(page.cut);
        // Every container that is opened is closed.
        Fragments::read(&page.text).unwrap();
        page.text
    }

    #[test]
    fn a_page_that_is_too_long_ends_after_a_line_outside_code() {
        let short = PageText::within("- one\n".into(), 7).unwrap();
        assert!(!short.cut);
        assert_eq!(short.text, "- one\n");
        let list = "- one\n".repeat(300);
        assert_eq!(cut(list, 15), format!("- one\n- one\n{END}"));
        let code = format!("Before\n\n````text\n```\n{}", "é\n".repeat(900));
        assert_eq!(cut(code, 100), format!("Before\n\n{END}"));
    }

    #[test]
    fn a_table_ends_with_a_whole_row() {
        let head = "| Crane | Lifts |\n| --- | ---: |\n";
        let row = "| North | 12 |\n";
        let table = format!("Cranes.\n\n{head}{}", row.repeat(200));
        let before = "Cranes.\n\n".len();
        assert_eq!(
            cut(
                table.clone(),
                stored(head) + 2 * stored(row) + before + 5
            ),
            format!("Cranes.\n\n{head}{row}{row}{END}")
        );
        // A heading without a row is no table.
        assert_eq!(
            cut(table, before + stored(head) + 5),
            format!("Cranes.\n\n{END}")
        );
    }

    #[test]
    fn a_cut_inside_a_container_closes_it() {
        let lines = "- a line of a list\n".repeat(200);
        for open in [
            Boundary::Outline,
            Boundary::Badges,
            Boundary::Tree { label: "Cranes".into() },
            Boundary::Admonition {
                category:    "note".into(),
                title:       "Cranes".into(),
                collapsible: false,
                expanded:    false,
            },
        ] {
            let open = open.markdown().unwrap();
            let end = Boundary::End.markdown().unwrap();
            let text = format!("Before\n{open}{lines}{end}");
            let page = cut(text, 200);
            assert!(page.contains("- a line of a list\n"), "{page}");
            assert!(page.ends_with(&format!("{end}{END}")), "{page}");
        }
    }

    #[test]
    fn a_container_that_must_be_whole_is_left_out() {
        let cell = |text: &str| {
            format!(
                "{}{text}{}",
                Boundary::Cell.markdown().unwrap(),
                Boundary::End.markdown().unwrap()
            )
        };
        let table = Boundary::parse(
            "{\"kind\":\"table\",\"columns\":[{\"title\":\"A\",\"percent\":\
             50},{\"title\":\"B\",\"percent\":50}]}",
        )
        .unwrap();
        let alternatives = format!(
            "{}{}",
            Boundary::Alternatives.markdown().unwrap(),
            Boundary::Alternative { title: "North".into(), slug: None }
                .markdown()
                .unwrap()
        );
        let figure = Boundary::Figure { max_width_px: None };
        for open in [
            format!(
                "{}{}{}",
                table.markdown().unwrap(),
                cell("one"),
                Boundary::Cell.markdown().unwrap()
            ),
            alternatives,
            figure.markdown().unwrap(),
        ] {
            let text = format!("Before\n{open}{}", "- a line\n".repeat(200));
            assert_eq!(cut(text, 700), format!("Before\n\n{END}"));
        }
    }
}
