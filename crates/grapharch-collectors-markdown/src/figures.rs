//! Semantic figures retain image, caption, attribution and bounded size intent.
use {
    anyhow::{Result, ensure},
    grapharch_collectors_image::image_source,
    grapharch_core::{
        content_blocks::Boundary,
        dataset::identity,
        diagnostics::{Diagnostic, Severity, SourceLocation},
        image_hints::{ColorScheme, CssLength, ImageHints},
        quality_result::QualityResult,
    },
    oxrdf::{NamedNode, Quad},
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd},
    regex::{Captures, Regex},
    std::{
        collections::{BTreeMap, VecDeque},
        ops::Range,
        sync::LazyLock,
    },
};

/// A figure and its content.
static FIGURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<figure\b([^>]*)>(.*?)</figure\s*>")
        .expect("valid pattern")
});
/// The content of a figure before its trailing caption, and the caption.
static CAPTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^(.*?)<figcaption\b([^>]*)>(.*?)</figcaption\s*>\s*$")
        .expect("valid pattern")
});
/// The start or the end of a caption.
static CAPTION_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)</?figcaption\b[^>]*>").expect("valid pattern")
});
/// Attributes that say only that the content of a tag is Markdown, in the
/// forms that `md_in_html` of Python Markdown reads.
static MARKDOWN_HINT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)^\s*(?:markdown(?:\s*=\s*(?:"(?:1|span|block)"|'(?:1|span|block)'|1|span|block))?\s*)?$"#,
    )
    .expect("valid pattern")
});
/// The line of its file that a figure is at, which [`separate`] writes on it.
static LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#" data-grapharch-line="([0-9]+)"$"#).expect("valid pattern")
});

/// The lines of a file that its figures are at.
#[derive(Default)]
pub struct FigureLines(
    // bounded: the figures of one capped Markdown source.
    BTreeMap<String, VecDeque<usize>>,
);
impl FigureLines {
    /// Those of `body`, which follows `skipped` lines of its file.
    pub fn read(body: &str, skipped: usize) -> Result<Self> {
        let mut lines = Self::default();
        let mut line = skipped + 1;
        let mut offset = 0;
        // A figure in an admonition is indented, and is not code there.
        for figure in figures(body, Literal::Fenced)? {
            let start = figure.get(0).expect("the whole match").start();
            line += body[offset..start].matches('\n').count();
            offset = start;
            lines
                .0
                .entry(Self::key(&figure[0]))
                .or_default()
                .push_back(line);
        }
        Ok(lines)
    }

    /// The same text for a figure, however it is laid out.
    fn key(figure: &str) -> String { figure.split_whitespace().collect() }

    fn take(&mut self, figure: &str) -> Option<usize> {
        self.0.get_mut(&Self::key(figure))?.pop_front()
    }
}

/// Give the content of each figure Markdown blocks of its own. Markdown reads
/// it as raw HTML when no empty lines are around it, and as code when it is
/// indented far enough; then nothing that reads images, links, icons or
/// footnotes would see it.
pub fn separate(body: &str, lines: &mut FigureLines) -> Result<String> {
    let mut output = String::new();
    let mut offset = 0;
    for figure in figures(body, Literal::Code)? {
        let matched = figure.get(0).expect("the whole match");
        output.push_str(&body[offset..matched.start()]);
        offset = matched.end();
        // A figure in a list item stays in it.
        let line = output.rfind('\n').map_or(0, |at| at + 1);
        let indent = Some(&output[line..])
            .filter(|before| before.trim().is_empty())
            .unwrap_or_default()
            .to_owned();
        let mut open = if MARKDOWN_HINT.is_match(&figure[1]) {
            "<figure markdown".to_owned()
        } else {
            format!("<figure{}", &figure[1])
        };
        if let Some(line) = lines.take(matched.as_str()) {
            open.push_str(&format!(" data-grapharch-line=\"{line}\""));
        }
        open.push('>');
        output.push_str(&open);
        output.push_str("\n\n");
        let content = figure.get(2).map_or("", |content| content.as_str());
        let mut block = |text: &str| {
            let text = unindented(text);
            if text.is_empty() {
                return;
            }
            for line in text.lines() {
                if !line.is_empty() {
                    output.push_str(&indent);
                    output.push_str(line);
                }
                output.push('\n');
            }
            output.push('\n');
        };
        let mut read = 0;
        for tag in CAPTION_TAG.find_iter(content) {
            block(&content[read..tag.start()]);
            block(tag.as_str());
            read = tag.end();
        }
        block(&content[read..]);
        block("</figure>");
        // The last block ends with an empty line of its own.
        let rest = &body[offset..];
        offset += rest.len() - rest.trim_start_matches('\n').len();
    }
    output.push_str(&body[offset..]);
    Ok(output)
}

/// What of a Markdown source is not a figure, whatever it says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Literal {
    /// Code, in a fence, indented or in a line.
    Code,
    /// Code, but not what is only indented.
    Fenced,
}

/// The figures of `body`, in order, without those that are `literal`.
fn figures(body: &str, literal: Literal) -> Result<Vec<Captures<'_>>> {
    ensure!(
        body.len() <= 1024 * 1024,
        "figure source exceeds 1 MiB"
    );
    let mut protected = Vec::<Range<usize>>::new(); // bounded: a capped Markdown source.
    let mut start = None;
    for (event, range) in
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
    {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                start = (literal == Literal::Code ||
                    matches!(kind, CodeBlockKind::Fenced(_)))
                .then_some(range.start);
            },
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = start.take() {
                    protected.push(start..range.end);
                }
            },
            Event::Code(_) => protected.push(range),
            _ => {},
        }
    }
    let mut protected = protected.into_iter().peekable();
    // bounded: a capped Markdown source.
    Ok(FIGURE
        .captures_iter(body)
        .filter(|figure| {
            let start = figure.get(0).expect("the whole match").start();
            while protected.next_if(|range| range.end <= start).is_some() {}
            protected.peek().is_none_or(|range| start < range.start)
        })
        .collect())
}

/// A figure that is shown as ordinary content.
#[derive(Debug, PartialEq, Eq)]
pub struct UnreadFigure {
    /// The line that it is at, unless another file has it.
    line:   Option<usize>,
    reason: String,
}
impl UnreadFigure {
    const CODE: &'static str = "figure-shown-as-content";

    pub fn quads(&self, about: &NamedNode, file: &str) -> Result<Vec<Quad>> {
        let line = self.line.map(u32::try_from).transpose()?;
        let id = identity("figure-diagnostic", &[
            about.as_str(),
            &line.unwrap_or_default().to_string(),
            &self.reason,
        ]);
        let issue = Diagnostic::new(
            Severity::Warning,
            Self::CODE,
            format!(
                "a figure is shown as ordinary content: {}",
                self.reason
            ),
            about.as_str(),
        )
        .at(line.map_or_else(
            || SourceLocation::file(file),
            |line| SourceLocation::line(file, line),
        ));
        QualityResult::contributed(about, id, &issue)
    }
}

/// A body with its figures as typed boundaries, and those that are none.
pub struct Normalized {
    pub body:     String,
    // bounded: the figures of one capped Markdown source.
    pub warnings: Vec<UnreadFigure>,
}

pub fn normalize(body: &str) -> Result<Normalized> {
    let mut output = String::new();
    let mut warnings = Vec::new();
    let mut offset = 0;
    for figure in figures(body, Literal::Code)? {
        let matched = figure.get(0).expect("the whole match");
        output.push_str(&body[offset..matched.start()]);
        offset = matched.end();
        let attributes = LINE.replace(&figure[1], "");
        match Figure::read(&attributes, &figure[2]) {
            Ok(figure) => output.push_str(&figure.markdown()?),
            Err(error) => {
                warnings.push(UnreadFigure {
                    line:   LINE
                        .captures(&figure[1])
                        .map(|line| line[1].parse())
                        .transpose()?,
                    reason: error.to_string(),
                });
                output.push_str("\n\n");
                output.push_str(&CAPTION_TAG.replace_all(&figure[2], "\n\n"));
                output.push_str("\n\n");
            },
        }
    }
    output.push_str(&body[offset..]);
    Ok(Normalized { body: output, warnings })
}

/// One picture or table, with what the page says of it.
struct Figure {
    content:      String,
    caption:      Option<String>,
    max_width_px: Option<u16>,
}
impl Figure {
    fn read(attributes: &str, content: &str) -> Result<Self> {
        ensure!(
            MARKDOWN_HINT.is_match(attributes),
            "it has other attributes than `markdown`"
        );
        let (content, caption) = match CAPTION.captures(content) {
            Some(parts) => {
                ensure!(
                    MARKDOWN_HINT.is_match(&parts[2]),
                    "its caption has other attributes than `markdown`"
                );
                (unindented(&parts[1]), unindented(&parts[3]))
            },
            None => (unindented(content), String::new()),
        };
        ensure!(
            !CAPTION_TAG.is_match(&content),
            "it has more than one caption, or one that is not at its end"
        );
        ensure!(
            caption.len() <= 16 * 1024,
            "its caption exceeds 16384 bytes"
        );
        let (content, max_width_px) = FigureWidth::take(&content)?;
        let table =
            Parser::new_ext(&content, grapharch_core::markdown::options())
                .next()
                .is_some_and(|event| {
                    matches!(event, Event::Start(Tag::Table(_)))
                });
        if table {
            validate_table(&content)?;
        } else {
            validate_image(&content)?;
        }
        Ok(Self {
            content,
            caption: (!caption.is_empty()).then_some(caption),
            max_width_px,
        })
    }

    fn markdown(&self) -> Result<String> {
        let mut output =
            Boundary::Figure { max_width_px: self.max_width_px }.markdown()?;
        output.push_str(&self.content);
        output.push('\n');
        if let Some(caption) = &self.caption {
            output.push_str(&Boundary::Caption.markdown()?);
            output.push_str(caption);
            output.push('\n');
            output.push_str(&Boundary::End.markdown()?);
        }
        output.push_str(&Boundary::End.markdown()?);
        Ok(output)
    }
}

/// `text` without the empty lines around it and the indentation that all its
/// lines have.
fn unindented(text: &str) -> String {
    // The first line may follow a tag, or be less or more indented than the
    // lines of the same paragraph.
    let Some((first, rest)) = text
        .trim_start()
        .split_once('\n')
        .map(|(first, rest)| (first, rest.trim_end()))
    else {
        return text.trim().to_owned();
    };
    let indent = |line: &str| line.len() - line.trim_start().len();
    let common = rest
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(indent)
        .min()
        .unwrap_or(0);
    let mut output = first.trim_end().to_owned();
    for line in rest.lines() {
        output.push('\n');
        // Indentation is ASCII or whole characters of the same line.
        output.push_str(line.get(common..).unwrap_or("").trim_end());
    }
    output.trim_end().to_owned()
}

/// One picture, or its light and its dark rendition.
fn validate_image(content: &str) -> Result<()> {
    let mut renditions = Vec::new(); // bounded: a capped Markdown source.
    let mut inside_image = false;
    for event in Parser::new(content) {
        match event {
            Event::Start(Tag::Image { title, .. }) => {
                renditions.push(ImageHints::parse(&title)?.color_scheme);
                inside_image = true;
            },
            Event::End(TagEnd::Image) => inside_image = false,
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {},
            Event::Text(_) | Event::Code(_) if inside_image => {},
            Event::SoftBreak if !inside_image => {},
            Event::Text(text) if text.trim().is_empty() => {},
            _ => {
                anyhow::bail!(
                    "it has more than one Markdown image or table and a \
                     caption"
                )
            },
        }
    }
    ensure!(
        matches!(
            renditions[..],
            [_] | [Some(ColorScheme::Light), Some(ColorScheme::Dark)] |
                [Some(ColorScheme::Dark), Some(ColorScheme::Light)]
        ),
        "it needs one image, or the light and the dark version of one"
    );
    Ok(())
}

/// The width that the images of a figure ask for, which is that of the figure.
struct FigureWidth;
impl FigureWidth {
    /// Take the width in pixels from the images in `content`. An image with a
    /// height too, or with a relative width, keeps its own size.
    fn take(content: &str) -> Result<(String, Option<u16>)> {
        let mut output = String::new();
        let mut offset = 0;
        let mut widest = None;
        for (event, range) in Parser::new(content).into_offset_iter() {
            let Event::Start(Tag::Image { dest_url, title, .. }) = event else {
                continue
            };
            let hints = ImageHints::parse(&title)?;
            let Some(pixels) = hints
                .width
                .as_ref()
                .filter(|_| hints.height.is_none())
                .and_then(CssLength::pixels)
            else {
                continue
            };
            ensure!(
                (1.0..=2048.0).contains(&pixels),
                "its width is not 1–2048 pixels"
            );
            // In range, so the conversion keeps the value.
            widest = widest.max(Some(pixels.round() as u16));
            let raw = &content[range.clone()];
            output.push_str(&content[offset..range.start]);
            output.push_str(&image_source::image(
                &raw[..image_source::alt_end(raw)?],
                &dest_url,
                &ImageHints { width: None, ..hints }.encoded()?,
            ));
            offset = range.end;
        }
        output.push_str(&content[offset..]);
        Ok((output, widest))
    }
}

fn validate_table(body: &str) -> Result<()> {
    let mut tables = 0;
    let mut depth = 0;
    for event in Parser::new_ext(body, grapharch_core::markdown::options()) {
        match event {
            Event::Start(Tag::Table(_)) => {
                tables += 1;
                depth += 1;
            },
            Event::End(TagEnd::Table) => depth -= 1,
            _ => {
                ensure!(
                    depth == 1,
                    "it has more than one Markdown table and a caption"
                )
            },
        }
    }
    ensure!(
        tables == 1 && depth == 0,
        "it needs one complete Markdown table"
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::{FigureLines, normalize, separate};

    fn separated(source: &str) -> String {
        separate(source, &mut FigureLines::default()).unwrap()
    }

    #[test]
    fn what_is_no_figure_stays_content_and_is_reported_with_its_line() {
        let figure = "<figure markdown>\n![A](a.svg)\n<figcaption>A \
                      caption</figcaption>\n</figure>";
        let code = format!("```html\n{figure}\n```");
        assert_eq!(normalize(&code).unwrap().body, code);
        for source in [
            figure.replace(" markdown", " onclick=\"x\""),
            figure.replace("<figcaption", "<figcaption class=\"x\""),
            figure.replace("![A](a.svg)", "ordinary prose"),
            figure.replace("![A](a.svg)", "![A](a.svg)\n![B](b.svg)"),
            figure.replace("![A](a.svg)", "```rust\nif a {\n    b\n}\n```"),
            figure.replace(
                "![A](a.svg)",
                "![A](<a.svg> \"grapharch:image \
                 {\\\"width\\\":\\\"9999\\\"}\")",
            ),
        ] {
            let page = format!("{code}\n\nText.\n\n{source}\n\nAfter.\n");
            let mut lines = FigureLines::read(&page, 3).unwrap();
            let read =
                normalize(&separate(&page, &mut lines).unwrap()).unwrap();
            assert_eq!(read.warnings.len(), 1, "{source}");
            assert_eq!(read.warnings[0].line, Some(13), "{source}");
            let after = &read.body[code.len()..];
            assert!(!after.contains("<fig"), "{after}");
            assert!(after.contains("\n\nA caption\n\n"), "{after}");
            assert!(after.contains("After."), "{after}");
            if source.contains("rust") {
                assert!(after.contains("\n    b\n"), "{after}");
            }
        }
    }

    #[test]
    fn a_figure_needs_no_caption() {
        for source in [
            "<figure markdown=\"span\">\n  ![A](a.svg)\n</figure>",
            "<figure markdown>\n![A](a.svg)\n<figcaption></figcaption>\n</\
             figure>",
        ] {
            let read = normalize(&separated(source)).unwrap();
            assert!(read.warnings.is_empty(), "{:?}", read.warnings);
            assert!(read.body.contains("\"figure\""), "{}", read.body);
            assert!(
                !read.body.contains("\"caption\""),
                "{}",
                read.body
            );
        }
    }

    #[test]
    fn every_form_of_a_figure_becomes_the_same_blocks() {
        let blocks = |hint: &str| {
            [
                "<figure markdown>",
                "![A](a.svg)",
                &format!("<figcaption{hint}>"),
                "The caption",
                "</figcaption>",
                "</figure>",
                "",
            ]
            .join("\n\n")
        };
        for hint in [
            "",
            " markdown",
            " markdown=\"span\"",
            " markdown='block'",
            " markdown=1",
        ] {
            for source in [
                format!(
                    "<figure{hint}>\n![A](a.svg)\n<figcaption{hint}>The \
                     caption</figcaption>\n</figure>"
                ),
                format!(
                    "<figure{hint}>\n    ![A](a.svg)\n    \
                     <figcaption{hint}>\n      The caption\n    \
                     </figcaption>\n</figure>"
                ),
                format!(
                    "<figure{hint}>\n\n![A](a.svg)\n\n<figcaption{hint}>The \
                     caption</figcaption>\n\n</figure>"
                ),
            ] {
                assert_eq!(separated(&source), blocks(hint), "{source}");
            }
        }
        assert_eq!(separated(&blocks("")), blocks(""));
        let item =
            "- An item\n\n  <figure markdown>\n  ![A](a.svg)\n  </figure>\n";
        assert!(separated(item).contains("\n  ![A](a.svg)\n"));
        let code = "```html\n<figure markdown>\n![A](a.svg)\n</figure>\n```";
        assert_eq!(separated(code), code);
    }
}
