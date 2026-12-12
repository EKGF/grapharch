//! Legal text in a PDF is prose, not code. A plain-text licence is collected
//! as one preformatted block; here it becomes justified paragraphs, which the
//! theme's notice style typesets, and its separator lines become rules.
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Tag, TagEnd};

/// Characters a line may repeat to separate the parts of a licence.
const SEPARATORS: [char; 4] = ['=', '-', '*', '_'];

/// Shortest repeated-character line read as a separator.
const MIN_SEPARATOR: usize = 3;

/// The Markdown events of a legal text, with each indented (preformatted)
/// block replaced by its paragraphs.
pub(in crate::publication::renderers) fn paragraphs(
    events: Vec<Event<'_>>,
) -> Vec<Event<'_>> {
    let mut output = Vec::with_capacity(events.len());
    let mut block: Option<String> = None;
    for event in events {
        match (event, &mut block) {
            (Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)), None) => {
                block = Some(String::new());
            },
            (Event::Text(text), Some(source)) => source.push_str(&text),
            (Event::End(TagEnd::CodeBlock), Some(_)) => {
                let source = block.take().unwrap_or_default();
                output.extend(prose(&source));
            },
            (event, _) => output.push(event),
        }
    }
    output
}

/// Paragraphs separated by blank lines, each line break a space.
fn prose(source: &str) -> Vec<Event<'static>> {
    let mut events = Vec::new();
    let mut paragraph = Vec::<&str>::new();
    let flush = |paragraph: &mut Vec<&str>, events: &mut Vec<_>| {
        if !paragraph.is_empty() {
            events.extend([
                Event::Start(Tag::Paragraph),
                Event::Text(CowStr::from(paragraph.join(" "))),
                Event::End(TagEnd::Paragraph),
            ]);
            paragraph.clear();
        }
    };
    for line in source.lines().map(str::trim) {
        if line.is_empty() {
            flush(&mut paragraph, &mut events);
        } else if separator(line) {
            flush(&mut paragraph, &mut events);
            events.push(Event::Rule);
        } else {
            paragraph.push(line);
        }
    }
    flush(&mut paragraph, &mut events);
    events
}

fn separator(line: &str) -> bool {
    let mut characters = line.chars();
    characters.next().is_some_and(|first| {
        SEPARATORS.contains(&first) &&
            line.len() >= MIN_SEPARATOR &&
            characters.all(|c| c == first)
    })
}

#[cfg(test)]
mod tests {
    use {
        super::paragraphs,
        pulldown_cmark::{Event, Parser, Tag},
    };

    fn texts(markdown: &str) -> Vec<String> {
        paragraphs(Parser::new(markdown).collect())
            .into_iter()
            .filter_map(|event| {
                match event {
                    Event::Text(text) => Some(text.into_string()),
                    Event::Rule => Some("<rule>".into()),
                    _ => None,
                }
            })
            .collect()
    }

    #[test]
    fn wrapped_licence_lines_join_into_paragraphs_and_separators_into_rules() {
        assert_eq!(
            texts(
                "# LICENSE\n\n    MIT License\n\n    Permission is \
                 granted,\n    free of charge.\n\n    =====\n\n      \
                 Indented note\n      continues.\n"
            ),
            [
                "LICENSE",
                "MIT License",
                "Permission is granted, free of charge.",
                "<rule>",
                "Indented note continues.",
            ]
        );
    }

    #[test]
    fn fenced_code_in_legal_text_stays_code() {
        let events: Vec<_> =
            paragraphs(Parser::new("```\nkeep\n```\n").collect());
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Start(Tag::CodeBlock(_))))
        );
    }
}
