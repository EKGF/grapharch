//! Semantic figures retain image, caption, attribution and bounded size intent.
use {
    anyhow::{Result, ensure},
    grapharch_core::{
        content_blocks::Boundary,
        image_hints::{ColorScheme, ImageHints},
    },
    pulldown_cmark::{Event, Parser, Tag, TagEnd},
    regex::Regex,
    std::sync::LazyLock,
};

/// A figure and its content.
static FIGURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<figure\b([^>]*)>(.*?)</figure\s*>")
        .expect("valid pattern")
});
/// The content of a figure before its trailing caption, and the caption.
static CAPTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^(.*?)<figcaption\s*>(.*?)</figcaption\s*>\s*$")
        .expect("valid pattern")
});
/// A trailing width attribute.
static WIDTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\s*\{\s*width="([0-9]+)"\s*\}\s*$"#).expect("valid pattern")
});
pub fn normalize(body: &str) -> Result<String> {
    ensure!(
        body.len() <= 1024 * 1024,
        "figure source exceeds 1 MiB"
    );
    let mut protected = Vec::new(); // bounded: a capped Markdown source.
    let mut start = None;
    for (event, range) in
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
    {
        match event {
            Event::Start(Tag::CodeBlock(_)) => start = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = start.take() {
                    protected.push(start..range.end);
                }
            },
            Event::Code(_) => protected.push(range),
            _ => {},
        }
    }
    let mut output = String::new();
    let mut offset = 0;
    let mut count = 0;
    for capture in FIGURE.captures_iter(body) {
        let matched = capture.get(0).unwrap();
        if protected
            .iter()
            .any(|range| range.contains(&matched.start()))
        {
            continue;
        }
        count += 1;
        ensure!(count <= 128, "figure count exceeds 128");
        ensure!(
            matches!(capture[1].trim(), "" | "markdown"),
            "figure supports only its Markdown content hint"
        );
        let parts = CAPTION.captures(&capture[2]).ok_or_else(|| {
            anyhow::anyhow!("figure requires one trailing figcaption")
        })?;
        let mut image = parts[1].trim().to_string();
        let mut max_width_px = None;
        if let Some(capture) = WIDTH.captures(&image) {
            let pixels: u16 = capture[1].parse()?;
            ensure!(
                (1..=2048).contains(&pixels),
                "figure width must be 1–2048 pixels"
            );
            max_width_px = Some(pixels);
            image.truncate(capture.get(0).unwrap().start());
        }
        let table =
            Parser::new_ext(&image, grapharch_core::markdown::options())
                .next()
                .is_some_and(|event| {
                    matches!(event, Event::Start(Tag::Table(_)))
                });
        if table {
            validate_table(&image)?;
        } else {
            // One picture, or its light and its dark rendition.
            let mut renditions = Vec::new(); // bounded: a capped Markdown source.
            let mut inside_image = false;
            for event in Parser::new(&image) {
                match event {
                    Event::Start(Tag::Image { title, .. }) => {
                        renditions
                            .push(ImageHints::parse(&title)?.color_scheme);
                        inside_image = true;
                    },
                    Event::End(TagEnd::Image) => inside_image = false,
                    Event::Start(Tag::Paragraph) |
                    Event::End(TagEnd::Paragraph) => {},
                    Event::Text(_) | Event::Code(_) if inside_image => {},
                    Event::SoftBreak if !inside_image => {},
                    Event::Text(text) if text.trim().is_empty() => {},
                    _ => {
                        anyhow::bail!(
                            "figure body must contain one Markdown image"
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
                "figure body requires exactly one image, or its light and \
                 dark versions"
            );
        }
        let caption = parts[2].trim();
        ensure!(
            !caption.is_empty() && caption.len() <= 16 * 1024,
            "figure caption must contain 1–16384 bytes"
        );
        output.push_str(&body[offset..matched.start()]);
        output.push_str(&Boundary::Figure { max_width_px }.markdown()?);
        output.push_str(&image);
        output.push('\n');
        output.push_str(&Boundary::Caption.markdown()?);
        output.push_str(caption);
        output.push('\n');
        output.push_str(&Boundary::End.markdown()?);
        output.push_str(&Boundary::End.markdown()?);
        offset = matched.end();
    }
    output.push_str(&body[offset..]);
    Ok(output)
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
                    "figure table must contain exactly one Markdown table"
                )
            },
        }
    }
    ensure!(
        tables == 1 && depth == 0,
        "figure requires one complete Markdown table"
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::normalize;
    #[test]
    fn figures_reject_active_attributes_and_preserve_literal_examples() {
        let figure = "<figure markdown>![A](a.svg)<figcaption>A \
                      caption</figcaption></figure>";
        let code = format!("```html\n{figure}\n```");
        assert_eq!(normalize(&code).unwrap(), code);
        assert!(
            normalize(
                &figure.replace("figure markdown>", "figure onclick=\"x\"> ")
            )
            .is_err()
        );
        assert!(
            normalize(&figure.replace("![A](a.svg)", "ordinary prose"))
                .is_err()
        );
        assert!(
            normalize(
                &figure.replace("![A](a.svg)", "![A](a.svg){ width=\"9999\" }")
            )
            .is_err()
        );
    }
}
