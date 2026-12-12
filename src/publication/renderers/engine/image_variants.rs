//! Print keeps the light, wide alternatives of authored images.
use {
    crate::publication::core::image_hints::{
        ColorScheme,
        ImageHints,
        Viewport,
    },
    anyhow::Result,
    pulldown_cmark::{Event, Tag, TagEnd},
};
pub(in crate::publication::renderers) fn print_events<'a>(
    events: &[Event<'a>],
) -> Result<Vec<Event<'a>>> {
    let mut output = Vec::new(); // bounded: input is one capped Markdown fragment.
    let mut hiding = false;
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
                continue;
            }
        }
        if matches!(event, Event::Start(Tag::Paragraph)) {
            paragraph = Some(output.len());
        }
        if matches!(event, Event::End(TagEnd::Paragraph)) &&
            let Some(start) = paragraph.take()
        {
            let empty = output[start + 1..].iter().all(|event| {
                match event {
                    Event::SoftBreak | Event::HardBreak => true,
                    Event::Text(text) => text.trim().is_empty(),
                    _ => false,
                }
            });
            if empty {
                output.truncate(start);
                continue;
            }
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
