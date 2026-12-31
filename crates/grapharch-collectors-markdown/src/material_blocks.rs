//! Normalize indentation-based Material authoring syntax at collection time.
use {
    anyhow::{Result, ensure},
    grapharch_core::content_blocks::Boundary,
};
/// What reading the blocks of a Markdown source found.
#[derive(Default)]
pub struct Reading {
    /// The Markdown with typed boundaries.
    body:       String,
    containers: usize,
    // bounded: the lines of a source of at most 1 MiB.
    pub slips:  Vec<Slip>,
    // bounded: as `slips`.
    pub fences: Vec<CodeFence>,
}

/// A mistake in the notation of a block, which does not keep the page from
/// being shown.
pub struct Slip {
    /// The one-based line in the source.
    pub line:    usize,
    pub message: String,
}

/// An opening code fence with a language.
pub struct CodeFence {
    /// The one-based line in the source.
    pub line:     usize,
    pub language: String,
}

/// The Markdown `body` with typed boundaries for its blocks.
pub fn normalize(body: &str) -> Result<String> {
    let reading = Reading::of(body)?;
    Ok(if reading.containers == 0 {
        body.to_owned()
    } else {
        reading.body
    })
}

impl Reading {
    /// Read the blocks of `body`.
    pub fn of(body: &str) -> Result<Self> {
        ensure!(
            body.len() <= 1024 * 1024,
            "Material Markdown exceeds 1 MiB"
        );
        let mut reading = Self::default();
        reading.body = parse(body, 0, 0, &mut reading)?;
        Ok(reading)
    }

    fn container(&mut self) -> Result<()> {
        self.containers += 1;
        ensure!(
            self.containers <= 256,
            "Material container count exceeds 256"
        );
        Ok(())
    }

    fn slip(&mut self, line: usize, message: impl Into<String>) {
        self.slips.push(Slip { line, message: message.into() });
    }
}

/// The line that starts a tab or an admonition.
struct Header {
    /// `None` when the line is shown as written.
    boundary: Option<Boundary>,
    slip:     Option<String>,
}

/// A title as written after the kind of a block.
struct Title {
    text:   String,
    /// Whether quotation marks are around it.
    quoted: bool,
}

impl Title {
    /// Most bytes of a title.
    const MAX: usize = 512;

    fn read(written: &str) -> Self {
        let written = written.trim();
        if let Some(inner) = written
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        {
            // A backslash that escapes nothing is part of the title.
            return Self {
                text:   serde_json::from_str(written)
                    .unwrap_or_else(|_| inner.to_owned()),
                quoted: true,
            };
        }
        Self {
            text:   written
                .trim_matches(['"', '\'', '\u{201c}', '\u{201d}'])
                .to_owned(),
            quoted: false,
        }
    }
}

impl Header {
    fn as_written(slip: &str) -> Self {
        Self { boundary: None, slip: Some(slip.to_owned()) }
    }

    /// The header that `line` is, if it starts a block.
    fn read(line: &str) -> Option<Self> {
        if let Some(rest) = line.strip_prefix("=== ") {
            return Some(Self::tab(rest));
        }
        let (rest, collapsible, expanded) =
            if let Some(rest) = line.strip_prefix("!!! ") {
                (rest, false, true)
            } else if let Some(rest) = line.strip_prefix("???+ ") {
                (rest, true, true)
            } else {
                (line.strip_prefix("??? ")?, true, false)
            };
        Some(Self::admonition(rest, collapsible, expanded))
    }

    fn tab(rest: &str) -> Self {
        let rest = rest.trim();
        // The title ends at its closing quotation mark; a slug may follow.
        let mut tokens =
            serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let (title, suffix) = match tokens.next() {
            Some(Ok(title)) => (title, rest[tokens.byte_offset()..].trim()),
            _ => {
                let title = Title::read(rest);
                if !title.quoted {
                    return Self::as_written(
                        "a content tab needs a title in quotation marks, such \
                         as === \"Title\"; the line is shown as written",
                    );
                }
                (title.text, "")
            },
        };
        if title.is_empty() || title.len() > Title::MAX {
            return Self::as_written(
                "the title of a content tab needs 1 to 512 bytes; the line is \
                 shown as written",
            );
        }
        let slug = suffix
            .strip_prefix("{#")
            .and_then(|suffix| suffix.strip_suffix('}'))
            .filter(|slug| grapharch_core::content_blocks::valid_tab_slug(slug))
            .map(str::to_owned);
        let slip = (slug.is_none() && !suffix.is_empty()).then(|| {
            format!(
                "{suffix:?} after the title of a content tab is not used; an \
                 identifier is written as {{#lower-case-words}}"
            )
        });
        Self {
            boundary: Some(Boundary::Alternative { title, slug }),
            slip,
        }
    }

    fn admonition(rest: &str, collapsible: bool, expanded: bool) -> Self {
        let rest = rest.trim();
        let (category, rest) =
            rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let category = category.trim_end_matches(':');
        if category.is_empty() ||
            category.len() > 64 ||
            !category
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Self::as_written(
                "an admonition needs a kind, such as !!! note; the line is \
                 shown as written",
            );
        }
        // The options that Material for MkDocs has for the place of the block
        // and for annotations come before the title.
        let mut rest = rest.trim();
        loop {
            let (word, after) =
                rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if !matches!(word, "inline" | "end" | "annotate") {
                break;
            }
            rest = after.trim();
        }
        let mut slip = None;
        // Other words before a quoted title are CSS classes in MkDocs.
        if let Some(at) = rest.find('"') &&
            at > 0 &&
            rest[at + 1..]
                .find('"')
                .is_some_and(|end| at + 1 + end + 1 == rest.len())
        {
            slip = Some(format!(
                "the option {:?} of an admonition is not used",
                rest[..at].trim()
            ));
            rest = &rest[at..];
        }
        let title = if rest.is_empty() {
            let mut chars = category.chars();
            chars.next().map_or_else(String::new, |first| {
                format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
            })
        } else {
            let title = Title::read(rest);
            if !title.quoted {
                slip = Some(format!(
                    "the title {:?} of an admonition needs quotation marks \
                     around it",
                    title.text
                ));
            }
            title.text
        };
        if title.len() > Title::MAX {
            return Self::as_written(
                "the title of an admonition has at most 512 bytes; the line \
                 is shown as written",
            );
        }
        Self {
            boundary: Some(Boundary::Admonition {
                category: category.to_owned(),
                title,
                collapsible,
                expanded,
            }),
            slip,
        }
    }
}

fn child(lines: &[&str], index: &mut usize) -> String {
    let mut body = String::new();
    while *index < lines.len() {
        let line = lines[*index];
        if line.trim().is_empty() {
            body.push('\n');
            *index += 1;
            continue;
        }
        let Some(content) = line.strip_prefix("    ") else {
            break;
        };
        body.push_str(content);
        body.push('\n');
        *index += 1;
    }
    body
}
/// The Markdown `body` with typed boundaries; `above` lines of the source
/// precede it.
fn parse(
    body: &str,
    depth: usize,
    above: usize,
    reading: &mut Reading,
) -> Result<String> {
    ensure!(depth < 16, "Material nesting exceeds 16");
    // bounded: one source body is capped at 1 MiB; recursive contents shrink.
    let lines: Vec<_> = body.lines().collect();
    let mut result = String::new();
    let mut index = 0;
    let mut in_tabs = false;
    let mut fence: Option<(char, usize)> = None;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start_matches(' ');
        let leading = line.len() - trimmed.len();
        let marker = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'));
        if let Some(c) = marker {
            let n = trimmed.chars().take_while(|v| *v == c).count();
            if leading <= 3 && n >= 3 {
                if fence.is_none() {
                    fence = Some((c, n));
                    if let Some(language) =
                        trimmed[n..].split_whitespace().next()
                    {
                        reading.fences.push(CodeFence {
                            line:     above + index + 1,
                            language: language.to_owned(),
                        });
                    }
                } else if fence.is_some_and(|(old, len)| old == c && n >= len) &&
                    trimmed[n..].trim().is_empty()
                {
                    fence = None;
                }
                result.push_str(line);
                result.push('\n');
                index += 1;
                continue;
            }
        }
        if fence.is_some() {
            result.push_str(line);
            result.push('\n');
            index += 1;
            continue;
        }
        if leading <= 3 &&
            trimmed.trim_end() == "<div class=\"grid cards\" markdown>"
        {
            reading.container()?;
            result.push_str(&Boundary::CardGroup.markdown()?);
            index += 1;
            let start = index;
            let mut literal: Option<(char, usize)> = None;
            while index < lines.len() {
                let text = lines[index].trim();
                if let Some(c) =
                    text.chars().next().filter(|c| matches!(c, '`' | '~'))
                {
                    let width = text.chars().take_while(|v| *v == c).count();
                    if width >= 3 {
                        if literal.is_none() {
                            literal = Some((c, width));
                        } else if literal
                            .is_some_and(|(old, n)| old == c && width >= n) &&
                            text[width..].trim().is_empty()
                        {
                            literal = None;
                        }
                    }
                } else if literal.is_none() {
                    if text == "</div>" {
                        break;
                    }
                    ensure!(
                        !text.starts_with("<div"),
                        "nested raw HTML in card group is unsupported"
                    );
                }
                index += 1;
            }
            ensure!(
                index < lines.len(),
                "unclosed Material card group"
            );
            let body = lines[start..index].join("\n");
            ensure!(
                !body.trim().is_empty(),
                "card group requires Markdown content"
            );
            result.push_str(&parse(&body, depth + 1, above + start, reading)?);
            result.push_str(&Boundary::End.markdown()?);
            index += 1;
            continue;
        }
        let Some(header) = Header::read(line) else {
            result.push_str(line);
            result.push('\n');
            index += 1;
            continue;
        };
        if let Some(slip) = header.slip {
            reading.slip(above + index + 1, slip);
        }
        let Some(boundary) = header.boundary else {
            result.push_str(line);
            result.push('\n');
            index += 1;
            continue;
        };
        let tab = matches!(boundary, Boundary::Alternative { .. });
        if tab && !in_tabs {
            result.push_str(&Boundary::Alternatives.markdown()?);
        }
        reading.container()?;
        result.push_str(&boundary.markdown()?);
        index += 1;
        let first = index;
        let body = child(&lines, &mut index);
        if body.trim().is_empty() {
            reading.slip(
                above + first,
                "nothing beneath this line is indented by four spaces, so the \
                 block is empty",
            );
        }
        result.push_str(&parse(&body, depth + 1, above + first, reading)?);
        result.push_str(&Boundary::End.markdown()?);
        // The tabs of one group follow each other.
        in_tabs = tab &&
            lines.get(index).is_some_and(|line| {
                matches!(
                    Header::read(line),
                    Some(Header {
                        boundary: Some(Boundary::Alternative { .. }),
                        ..
                    })
                )
            });
        if tab && !in_tabs {
            result.push_str(&Boundary::End.markdown()?);
        }
    }
    ensure!(
        result.len() <= 2 * 1024 * 1024,
        "normalized Material Markdown exceeds byte budget"
    );
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{Reading, normalize};
    #[test]
    fn literal_code_and_ordinary_markdown_are_unchanged() {
        for source in [
            "ordinary prose",
            "```text\n=== \"literal\"\n!!! info\n```\n",
            "    === \"indented code\"\n",
        ] {
            assert_eq!(normalize(source).unwrap(), source);
        }
    }
    #[test]
    fn nested_containers_preserve_markdown() {
        let source =
            "=== \"Audience\"\n\n    !!! principle \"One model\"\n\n        A \
             **shared** [source](source.md).\n\n=== \"Second\"\n\n    More.\n";
        let result = normalize(source).unwrap();
        assert!(result.contains("A **shared** [source](source.md)."));
        assert!(result.contains("\"category\":\"principle\""));
        assert!(!result.contains("!!! principle"));
    }

    #[test]
    fn a_slip_keeps_its_text_and_has_a_line() {
        for (source, kept, line) in [
            (
                "=== unquoted\n    content",
                "=== unquoted\n    content",
                Some(1),
            ),
            (
                "!!! note\nnot indented",
                "\nnot indented\n",
                Some(1),
            ),
            (
                "text\n\n??? warning float\n    content",
                "\"title\":\"float\"",
                Some(3),
            ),
            (
                "=== \"A\"\n\n    !!! tip Inner words\n        content",
                "\"title\":\"Inner words\"",
                Some(3),
            ),
            (
                "!!! note my-class \"Title\"\n    content",
                "\"title\":\"Title\"",
                Some(1),
            ),
            (
                "!!! note \"With \"inner\" marks\"\n    content",
                r#""title":"With \"inner\" marks""#,
                None,
            ),
            (
                "=== \"A\" { .wide }\n    content",
                "\"title\":\"A\"",
                Some(1),
            ),
            (
                "!!! note inline end \"T\"\n    content",
                "\"title\":\"T\"",
                None,
            ),
            (
                "!!! note \"\"\n    content",
                "\"title\":\"\"",
                None,
            ),
        ] {
            let body = normalize(source).unwrap();
            assert!(body.contains(kept), "{source}: {body}");
            let lines: Vec<_> = Reading::of(source)
                .unwrap()
                .slips
                .iter()
                .map(|slip| slip.line)
                .collect();
            assert_eq!(lines, Vec::from_iter(line), "{source}");
        }
    }
}
