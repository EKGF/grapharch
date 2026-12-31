//! Print keeps the light, wide alternatives of authored images.
use {
    anyhow::Result,
    grapharch_core::image_hints::{ColorScheme, ImageHints, Viewport},
    pulldown_cmark::{Event, Tag, TagEnd},
};

/// Whether `event` only separates what is around it.
fn is_gap(event: &Event<'_>) -> bool {
    match event {
        Event::SoftBreak | Event::HardBreak => true,
        Event::Text(text) => text.trim().is_empty(),
        _ => false,
    }
}

pub fn print_events<'a>(events: &[Event<'a>]) -> Result<Vec<Event<'a>>> {
    let mut output = Vec::new(); // bounded: input is one capped Markdown fragment.
    let mut hiding = false;
    // Whether a hidden image began its paragraph, so a gap after it does too.
    let mut leading = false;
    let mut paragraph = None;
    for event in events {
        if hiding {
            if matches!(event, Event::End(TagEnd::Image)) {
                hiding = false;
            }
            continue;
        }
        if let Event::Start(Tag::Image { title, .. }) = event {
            let hints = ImageHints::parse(title)?;
            if hints.color_scheme == Some(ColorScheme::Dark) ||
                hints.viewport == Some(Viewport::Narrow)
            {
                hiding = true;
                // The gap before it goes too: an image that is alone in its
                // paragraph is a block, and not a part of a line.
                output.pop_if(|event: &mut Event<'_>| is_gap(event));
                leading =
                    matches!(output.last(), Some(Event::Start(Tag::Paragraph)));
                continue;
            }
        }
        if std::mem::take(&mut leading) && is_gap(event) {
            continue;
        }
        if matches!(event, Event::Start(Tag::Paragraph)) {
            paragraph = Some(output.len());
        }
        if matches!(event, Event::End(TagEnd::Paragraph)) &&
            let Some(start) = paragraph.take() &&
            output[start + 1..].iter().all(is_gap)
        {
            output.truncate(start);
            continue;
        }
        output.push(event.clone());
    }
    Ok(output)
}
#[cfg(test)]
mod tests {
    use {
        super::print_events,
        pulldown_cmark::{Event, Parser, Tag},
    };
    #[test]
    fn print_leaves_no_gap_where_an_image_was() {
        let light = "![Light](light.svg \"grapharch:only-light\")";
        let dark = "![Dark](dark.svg \"grapharch:only-dark\")";
        let alone = Parser::new(light).collect::<Vec<_>>();
        for source in [
            format!("{light}\n{dark}"),
            format!("{dark}\n{light}"),
            format!("{light} {dark}"),
            format!("{dark} {light}"),
        ] {
            let events = Parser::new(&source).collect::<Vec<_>>();
            assert_eq!(print_events(&events).unwrap(), alone, "{source}");
        }
    }

    #[test]
    fn print_keeps_light_wide_images_without_empty_alternative_paragraphs() {
        let source = "![Light](light.svg \
                      \"grapharch:only-light;wide\")\n\n![Narrow \
                      light](narrow.svg \
                      \"grapharch:only-light;narrow\")\n\n![Dark](dark.svg \
                      \"grapharch:only-dark;wide\")\n\nText ![Inline \
                      dark](dark.svg \"grapharch:only-dark\") remains.";
        let events = Parser::new(source).collect::<Vec<_>>();
        let print = print_events(&events).unwrap();
        let images = print
            .iter()
            .filter_map(|event| {
                match event {
                    Event::Start(Tag::Image { dest_url, .. }) => {
                        Some(dest_url.as_ref())
                    },
                    _ => None,
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(images, ["light.svg"]);
        assert_eq!(
            print
                .iter()
                .filter(|event| matches!(event, Event::Start(Tag::Paragraph)))
                .count(),
            2
        );
        assert!(print.iter().any(|event| matches!(event,Event::Text(text) if text.contains("remains"))));
    }
}
