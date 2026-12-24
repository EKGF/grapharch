//! Normalize exact authored image color-scheme attributes into typed hints.
use {
    anyhow::{Result, ensure},
    grapharch_core::image_hints::{ColorScheme, ImageHints},
    pulldown_cmark::{Event, Parser, Tag},
    regex::Regex,
    std::sync::LazyLock,
};

/// A color-scheme attribute directly after an image.
static COLOR_SCHEME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[ \t]*\{[ \t]*\.(only-light|only-dark)[ \t]*\}")
        .expect("valid pattern")
});
pub fn normalize(body: &str) -> Result<String> {
    ensure!(
        body.len() <= 1024 * 1024,
        "image variant source exceeds 1 MiB"
    );
    let mut output = String::new();
    let mut offset = 0;
    let mut count = 0;
    for (event, range) in
        Parser::new_ext(body, grapharch_core::markdown::options())
            .into_offset_iter()
    {
        let Event::Start(Tag::Image { dest_url, title, .. }) = event else {
            continue
        };
        let Some(capture) = COLOR_SCHEME.captures(&body[range.end..]) else {
            continue
        };
        count += 1;
        ensure!(
            count <= 128,
            "image variants exceed 128 per source"
        );
        let scheme = if &capture[1] == "only-light" {
            ColorScheme::Light
        } else {
            ColorScheme::Dark
        };
        let mut hints = ImageHints::parse(&title)?;
        ensure!(
            hints.color_scheme.is_none() || hints.color_scheme == Some(scheme),
            "conflicting authored image color schemes"
        );
        hints.color_scheme = Some(scheme);
        let raw = &body[range.clone()];
        let alt_end = super::image_source::alt_end(raw)?;
        ensure!(
            !dest_url.contains(['<', '>', '\n', '\r']),
            "image variant destination must be a bounded Markdown URL"
        );
        output.push_str(&body[offset..range.start]);
        output.push_str(&super::image_source::image(
            &raw[..alt_end],
            &dest_url,
            &hints.encoded()?,
        ));
        offset = range.end + capture.get(0).unwrap().end();
    }
    output.push_str(&body[offset..]);
    Ok(output)
}
#[cfg(test)]
mod tests {
    use {
        super::normalize,
        grapharch_core::image_hints::{ColorScheme, ImageHints},
        pulldown_cmark::{Event, Parser, Tag},
    };
    #[test]
    fn variants_preserve_alt_title_and_literal_examples() {
        let input = "![A **model**](model.svg \"Copyright \
                     title\"){.only-light}\n\n![Interactive](model-dark.svg \
                     \"grapharch:interactive-svg\"){.only-dark}";
        let normalized = normalize(input).unwrap();
        let hints = Parser::new(&normalized)
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::Image { title, .. }) => {
                        Some(ImageHints::parse(&title).unwrap())
                    },
                    _ => None,
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(hints.len(), 2);
        assert_eq!(hints[0].title.as_deref(), Some("Copyright title"));
        assert_eq!(hints[0].color_scheme, Some(ColorScheme::Light));
        assert!(hints[1].interactive_svg);
        assert_eq!(hints[1].color_scheme, Some(ColorScheme::Dark));
        assert!(normalized.contains("A **model**"));
        let literal = format!("```markdown\n{input}\n```");
        assert_eq!(normalize(&literal).unwrap(), literal);
    }
}
