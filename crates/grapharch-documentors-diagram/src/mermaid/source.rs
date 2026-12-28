//! The source of a diagram as the drawing library reads it right.
//!
//! The library takes an apostrophe for an opening quotation mark, which it
//! isn't in Mermaid, and then drops the rest of the statement. A stand-in
//! takes its place while the library reads, and the labels get it back before
//! the layout measures them.
use {
    super::{drawing::Undrawable, statement::Statement},
    mermaid_rs_renderer::{DiagramKind, ParseOutput, ir::Graph},
};

/// A diagram's source with a stand-in for each apostrophe.
pub(super) struct Source {
    text:     String,
    stand_in: char,
}

impl Source {
    pub(super) fn try_new(code: &str) -> Result<Self, Undrawable> {
        // Unicode reserves these for a program's own use.
        let stand_in = ('\u{fdd0}'..='\u{fdef}')
            .find(|character| !code.contains(*character))
            .ok_or_else(|| {
                Undrawable::Invalid("it has reserved characters".into())
            })?;
        Ok(Self {
            text: code.replace('\'', stand_in.encode_utf8(&mut [0; 4])),
            stand_in,
        })
    }

    /// Read the diagram; its labels are those that the author wrote.
    pub(super) fn parse(&self) -> Result<ParseOutput, Undrawable> {
        let mut parsed = mermaid_rs_renderer::parse_mermaid_strict(&self.text)
            .map_err(|error| {
                Undrawable::Invalid(Undrawable::line(
                    &self.authored(&error.to_string()),
                ))
            })?;
        if parsed.graph.kind == DiagramKind::Flowchart {
            self.complete(&parsed.graph)?;
            for edge in &mut parsed.graph.edges {
                edge.label = edge.label.take().and_then(Self::unquoted);
            }
        }
        for label in Self::labels(&mut parsed.graph) {
            *label = self.authored(label);
        }
        Ok(parsed)
    }

    /// `text` with the apostrophes of the author.
    pub(super) fn authored(&self, text: &str) -> String {
        text.replace(self.stand_in, "'")
    }

    /// Refuse a flowchart of which the library left something out: it
    /// doesn't say so itself.
    fn complete(&self, graph: &Graph) -> Result<(), Undrawable> {
        let mut frontmatter = false;
        for (index, line) in self.text.lines().enumerate() {
            if line.trim() == "---" {
                frontmatter = !frontmatter;
                continue;
            }
            if frontmatter {
                continue;
            }
            for statement in Statement::of_line(line) {
                if statement.is_lost(graph) {
                    return Err(Undrawable::Lost {
                        line:      index + 1,
                        statement: Undrawable::line(
                            &self.authored(statement.as_str()),
                        ),
                    });
                }
            }
        }
        Ok(())
    }

    /// The label of an arrow without the quotation marks around it, which
    /// the library removes from other labels only.
    fn unquoted(label: String) -> Option<String> {
        let inner = label
            .strip_prefix('"')
            .and_then(|label| label.strip_suffix('"'))
            .filter(|inner| !inner.contains('"'));
        match inner {
            Some(inner) => {
                let inner = inner.trim();
                (!inner.is_empty()).then(|| inner.to_owned())
            },
            None => Some(label),
        }
    }

    fn labels(graph: &mut Graph) -> impl Iterator<Item = &mut String> {
        graph
            .nodes
            .values_mut()
            .map(|node| &mut node.label)
            .chain(graph.edges.iter_mut().flat_map(|edge| {
                [&mut edge.label, &mut edge.start_label, &mut edge.end_label]
                    .into_iter()
                    .flatten()
            }))
            .chain(graph.subgraphs.iter_mut().map(|part| &mut part.label))
            .chain(graph.state_notes.iter_mut().map(|note| &mut note.label))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(code: &str) -> Vec<String> {
        let mut graph = Source::try_new(code)
            .expect("a source")
            .parse()
            .expect("a diagram")
            .graph;
        let mut labels = Source::labels(&mut graph)
            .map(std::mem::take)
            .collect::<Vec<_>>();
        labels.sort();
        labels
    }

    #[test]
    fn an_apostrophe_is_a_character_of_its_label() {
        assert_eq!(
            labels(
                "flowchart LR\n A[\"The maker's plan\"] --> B[\"Plain \
                 plan\"]\n B -- it's up --> C[It's gone]\n subgraph \
                 S[\"Kites' shed\"]\n D['quoted']\n end\n"
            ),
            [
                "'quoted'",
                "It's gone",
                "Kites' shed",
                "Plain plan",
                "The maker's plan",
                "it's up",
            ]
        );
    }

    #[test]
    fn a_label_has_the_characters_that_the_author_wrote() {
        assert_eq!(
            labels(
                "flowchart LR\n %% it's a \"comment\n A[\"the maker\u{2019}s \
                 'plan'\"] -->|\"cut's\"| B[\"\u{fdd0}\"] %% isn't drawn\n"
            ),
            ["cut's", "the maker\u{2019}s 'plan'", "\u{fdd0}"]
        );
    }

    #[test]
    fn the_settings_before_a_diagram_are_no_statements() {
        assert_eq!(
            labels(
                "---\ntitle: A plan\nconfig:\n  look: classic\n---\nflowchart \
                 LR\n A --> B\n"
            ),
            ["A", "B"]
        );
    }

    #[test]
    fn a_state_diagram_keeps_its_apostrophes() {
        let labels = labels(
            "stateDiagram-v2\n [*] --> up : it's windy\n state \"Kite's up\" \
             as up\n note right of up : it's high\n",
        );
        for label in ["Kite's up", "it's high", "it's windy"] {
            assert!(
                labels.iter().any(|text| text == label),
                "{labels:?}"
            );
        }
    }

    #[test]
    fn the_quotation_marks_around_an_arrows_label_are_no_text() {
        assert_eq!(
            labels(
                "flowchart LR\n A -->|\"with quotes\"| B\n B -.->|bare| C\n C \
                 == \"thick\" ==> D\n D -->|say \"hi\"| A\n"
            ),
            [
                "A",
                "B",
                "C",
                "D",
                "bare",
                "say \"hi\"",
                "thick",
                "with quotes",
            ]
        );
    }
}
