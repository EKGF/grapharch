//! Definition lists: a term, and below it a line that starts with a colon
//! and a space.
use {
    super::page::Edit,
    grapharch_core::markdown::elements::Element,
    pulldown_cmark::{Event, Options, Parser, Tag, TagEnd},
    std::ops::Range,
};

pub(super) fn normalize(body: &str) -> String {
    if !body.contains(": ") && !body.contains(":\t") {
        return body.to_owned();
    }
    let options =
        grapharch_core::markdown::options() | Options::ENABLE_DEFINITION_LIST;
    let mut edits = Vec::new(); // bounded: the lists of one page.
    let mut depth = 0usize;
    let mut list: Option<List> = None;
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                match tag {
                    Tag::DefinitionList if depth == 0 => {
                        list = Some(List::new(range));
                    },
                    Tag::DefinitionListTitle if depth == 1 => {
                        if let Some(list) = &mut list {
                            list.term(body, range);
                        }
                    },
                    Tag::DefinitionListDefinition if depth == 1 => {
                        if let Some(list) = &mut list {
                            list.definition(body, range);
                        }
                    },
                    _ => {},
                }
                depth += 1;
            },
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if depth == 0 &&
                    matches!(tag, TagEnd::DefinitionList) &&
                    let Some(list) = list.take() &&
                    list.is_meant
                {
                    edits.push(Edit::new(
                        list.start..list.end,
                        format!(
                            "\n{}",
                            Element::Definitions.markdown(&list.content)
                        ),
                    ));
                }
            },
            _ => {},
        }
    }
    Edit::apply(body, edits)
}

struct List {
    start:    usize,
    /// Where its last definition ends.
    end:      usize,
    content:  String,
    /// Whether every definition has a space after its colon. `:icon: text`
    /// is no definition.
    is_meant: bool,
}

impl List {
    fn new(range: Range<usize>) -> Self {
        Self {
            start:    range.start,
            end:      range.end,
            content:  String::new(),
            is_meant: true,
        }
    }

    fn term(&mut self, body: &str, range: Range<usize>) {
        for line in body[range].trim().lines() {
            self.content.push_str(&Element::Term.markdown(line.trim()));
        }
    }

    fn definition(&mut self, body: &str, range: Range<usize>) {
        // The parser lets a list go on over the text that follows it.
        self.end = range.end;
        let written = body[range].trim_start();
        let Some(text) = written
            .strip_prefix(':')
            .filter(|text| text.starts_with([' ', '\t']))
        else {
            self.is_meant = false;
            return;
        };
        let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
        let indentation = rest
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start_matches(' ').len())
            .min()
            .unwrap_or(0);
        let mut content = first.trim().to_owned();
        for line in rest.lines() {
            content.push('\n');
            content.push_str(line.get(indentation..).unwrap_or(""));
        }
        self.content
            .push_str(&Element::Definition.markdown(content.trim_end()));
    }
}
