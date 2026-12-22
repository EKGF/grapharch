//! The rows of an outline: a table whose first cells are indented by their
//! level in a tree.
use {
    grapharch_core::content_blocks::OUTLINE_LEVEL,
    pulldown_cmark::{Event, Tag, TagEnd},
};

/// Where the next event is, in the table of an outline.
#[derive(Default)]
pub(super) enum Rows {
    #[default]
    Outside,
    /// A body row has started, and its first cell has not.
    Row,
    /// The first cell has started, and none of its content has.
    First,
    /// The content of the first cell has started.
    Content,
    /// The first cell has ended.
    Rest,
}

impl Rows {
    pub(super) fn event<'a>(
        &mut self,
        event: Event<'a>,
        output: &mut Vec<Event<'a>>,
    ) {
        match (&self, &event) {
            (_, Event::Start(Tag::TableRow)) => *self = Self::Row,
            (Self::Row, Event::Start(Tag::TableCell)) => *self = Self::First,
            (Self::First, Event::Text(text)) => {
                let name = text.trim_start_matches(OUTLINE_LEVEL);
                let level = text[..text.len() - name.len()].chars().count();
                *self = Self::Content;
                output.push(open(level));
                output.push(Event::Text(name.to_owned().into()));
                return;
            },
            (Self::First, _) => {
                *self = Self::Content;
                output.push(open(0));
            },
            _ => {},
        }
        if matches!(self, Self::Content) &&
            matches!(event, Event::End(TagEnd::TableCell))
        {
            *self = Self::Rest;
            output.push(Event::InlineHtml("</span>".into()));
        } else if matches!(self, Self::Rest) {
            // One element per cell, which a stylesheet can cut to some lines.
            match event {
                Event::Start(Tag::TableCell) => {
                    output.push(event);
                    output.push(Event::InlineHtml(
                        "<span class=\"ga-cell\">".into(),
                    ));
                    return;
                },
                Event::End(TagEnd::TableCell) => {
                    output.push(Event::InlineHtml("</span>".into()))
                },
                Event::End(TagEnd::TableRow) => *self = Self::Outside,
                _ => {},
            }
        }
        output.push(event);
    }
}

/// The indentation, which only sighted readers see, and the level, which
/// screen readers say.
fn open(level: usize) -> Event<'static> {
    Event::InlineHtml(
        format!(
            "<span class=\"ga-level\" style=\"--level:{level}\"><span \
             class=\"ga-level-name\">Level {} </span>",
            level + 1
        )
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use {
        grapharch_core::content_blocks::Boundary,
        pulldown_cmark::{Parser, html},
    };

    #[test]
    fn the_first_cell_of_each_row_states_its_level() {
        let source = format!(
            "{}| Name | Note |\n| --- | --- |\n| [Quay](q.md) | a |\n| \
             \u{2003}\u{2003}[Berth](b.md) | \u{2003}b |\n{}| Plain |\n| --- \
             |\n| \u{2003}text |\n",
            Boundary::Outline.markdown().unwrap(),
            Boundary::End.markdown().unwrap()
        );
        let mut output = String::new();
        html::push_html(
            &mut output,
            super::super::events(Parser::new_ext(
                &source,
                grapharch_core::markdown::options(),
            ))
            .unwrap(),
        );
        assert!(
            output.contains("<div class=\"ga-outline\">"),
            "{output}"
        );
        for row in [
            "<tr><td><span class=\"ga-level\" style=\"--level:0\"><span \
             class=\"ga-level-name\">Level 1 </span><a \
             href=\"q.md\">Quay</a></span></td><td><span \
             class=\"ga-cell\">a</span></td></tr>",
            "<tr><td><span class=\"ga-level\" style=\"--level:2\"><span \
             class=\"ga-level-name\">Level 3 </span><a \
             href=\"b.md\">Berth</a></span></td><td><span \
             class=\"ga-cell\">\u{2003}b</span></td></tr>",
            // The header has no level, and neither has another table.
            "<th>Name</th>",
            "<td>\u{2003}text</td>",
        ] {
            assert!(output.contains(row), "{row}: {output}");
        }
    }
}
