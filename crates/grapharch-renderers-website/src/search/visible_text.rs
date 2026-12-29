//! The words of a page that its readers see, which search looks through.
use {
    anyhow::Result,
    grapharch_class_diagram::Projection,
    grapharch_core::{content_blocks::Boundary, table_subject::Subject},
    pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd},
    std::collections::HashSet,
};

/// A fenced block that GraphArch writes for its renderers. The page shows
/// something made of it, and never the block itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DataBlock {
    Boundary,
    Subject,
    Diagram,
    /// A block without words that search knows of.
    Other,
}

impl DataBlock {
    /// How the languages of all these blocks start.
    const PREFIX: &str = "grapharch-";

    /// The kind of the block with the info string `info`; nothing for code,
    /// which the page shows as it is.
    fn of(info: &str) -> Option<Self> {
        let language = info.split_whitespace().next()?;
        Some(match language {
            grapharch_core::content_blocks::LANGUAGE => Self::Boundary,
            grapharch_core::table_subject::LANGUAGE => Self::Subject,
            grapharch_class_diagram::legend::LANGUAGE => Self::Diagram,
            other if other.starts_with(Self::PREFIX) => Self::Other,
            _ => return None,
        })
    }
}

/// The visible text of one page.
#[derive(Default)]
pub(super) struct VisibleText {
    // bounded: one page.
    text:  String,
    /// The names that a diagram of the page had already.
    // bounded: one page.
    drawn: HashSet<String>,
}

impl VisibleText {
    /// The text that the page with the Markdown `body` shows, on one line.
    pub(super) fn of(body: &str) -> Result<String> {
        let mut visible = Self::default();
        let mut events =
            Parser::new_ext(body, grapharch_core::markdown::options());
        while let Some(event) = events.next() {
            match event {
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                    let Some(block) = DataBlock::of(&info) else {
                        continue
                    };
                    let mut data = String::new(); // bounded: one page.
                    for event in events.by_ref() {
                        match event {
                            Event::Text(text) => data.push_str(&text),
                            Event::End(TagEnd::CodeBlock) => break,
                            _ => {},
                        }
                    }
                    visible.text.push(' ');
                    visible.data(block, &data)?;
                },
                Event::Text(value) | Event::Code(value) => {
                    visible.text.push_str(&value);
                },
                Event::SoftBreak | Event::HardBreak | Event::End(_) => {
                    visible.text.push(' ');
                },
                _ => {},
            }
        }
        // bounded: one page.
        let words: Vec<&str> = visible.text.split_whitespace().collect();
        Ok(words.join(" "))
    }

    /// Add what the page shows of `block`, which holds `data`.
    fn data(&mut self, block: DataBlock, data: &str) -> Result<()> {
        match block {
            DataBlock::Boundary => {
                if let Boundary::Alternative { title, .. } |
                Boundary::Admonition { title, .. } = Boundary::parse(data)?
                {
                    self.words(&title);
                }
            },
            DataBlock::Subject => {
                let subject = Subject::parse(data)?;
                self.words(&subject.identifier);
                self.words(&subject.iri);
            },
            DataBlock::Diagram => {
                for name in Projection::diagram(data)?.names() {
                    if self.drawn.insert(name.clone()) {
                        self.words(&name);
                    }
                }
            },
            DataBlock::Other => {},
        }
        Ok(())
    }

    fn words(&mut self, words: &str) {
        self.text.push_str(words);
        self.text.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use {
        super::VisibleText,
        grapharch_class_diagram::{Diagram, Edge, Node, NodeKind, Projection},
    };

    fn node(name: &str) -> Node {
        Node {
            id:       format!("https://harbour.example/v#{name}"),
            label:    name.into(),
            kind:     NodeKind::Class,
            link:     None,
            imported: false,
            datatype: false,
            from:     None,
        }
    }

    fn drawing(from: &str, to: &str) -> String {
        let projection = Projection::generate(Diagram {
            focus:   node(from),
            edges:   vec![Edge {
                inferred:  false,
                from:      node(from),
                relation:  "subclass of".into(),
                predicate: Some(
                    "http://www.w3.org/2000/01/rdf-schema#subClassOf".into(),
                ),
                to:        node(to),
            }],
            shapes:  Vec::new(),
            axioms:  Vec::new(),
            limited: false,
            context: Default::default(),
        })
        .unwrap();
        format!(
            "```{}\n{}\n```\n",
            grapharch_class_diagram::legend::LANGUAGE,
            serde_json::to_string(&projection).unwrap()
        )
    }

    #[test]
    fn a_diagram_has_the_names_it_shows_and_no_data() {
        let text = VisibleText::of(&format!(
            "# Tug\n\nPulls ships.\n\n{}\n{}\nThe end.\n",
            drawing("Tug", "Vessel"),
            drawing("Barge", "Vessel")
        ))
        .unwrap();
        assert_eq!(text, "Tug Pulls ships. Tug Vessel Barge The end.");
    }

    #[test]
    fn data_that_no_reader_sees_is_no_text_but_code_is() {
        let text = VisibleText::of(
            "Before.\n\n```grapharch-later\n{\"tide\":1}\n```\n\n```json\n{\"\
             berth\":2}\n```\n\n<script>\nlet hidden = \
             3;\n</script>\n\nAfter.\n",
        )
        .unwrap();
        assert_eq!(text, "Before. {\"berth\":2} After.");
    }
}
