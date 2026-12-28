//! Whether the drawing library read a whole statement of a flowchart. It
//! drops what it doesn't understand without an error.
use mermaid_rs_renderer::{DiagramKind, ir::Graph};

/// The first words of statements that add no text to a drawing.
const WITHOUT_TEXT: [&str; 11] = [
    "flowchart",
    "graph",
    "end",
    "direction",
    "classDef",
    "class",
    "style",
    "linkStyle",
    "click",
    "accTitle",
    "accDescr",
];
/// The link that Mermaid doesn't show.
const INVISIBLE: &str = "~~~";

/// One statement of a flowchart, without a comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Statement<'a>(&'a str);

impl<'a> Statement<'a> {
    /// The statements of `line`, which semicolons separate.
    // bounded: the source of one capped diagram.
    pub(super) fn of_line(line: &'a str) -> Vec<Self> {
        let mut statements = Vec::new();
        let (mut start, mut depth, mut quoted) = (0, 0_usize, false);
        let mut end = line.len();
        for (index, character) in line.char_indices() {
            match character {
                '"' => quoted = !quoted,
                _ if quoted => {},
                '%' if line[index..].starts_with("%%") => {
                    end = index;
                    break;
                },
                '[' | '(' | '{' => depth += 1,
                ']' | ')' | '}' => depth = depth.saturating_sub(1),
                ';' if depth == 0 => {
                    statements.push(&line[start..index]);
                    start = index + 1;
                },
                _ => {},
            }
        }
        statements.push(&line[start..end]);
        statements
            .into_iter()
            .map(str::trim)
            .filter(|statement| !statement.is_empty())
            .map(Self)
            .collect()
    }

    pub(super) fn as_str(self) -> &'a str { self.0 }

    /// Whether a word of the statement is missing in what the library reads
    /// in it. `graph` is the whole diagram.
    pub(super) fn is_lost(self, graph: &Graph) -> bool {
        let first = self
            .0
            .split(|character: char| {
                character.is_whitespace() || character == ':'
            })
            .next()
            .unwrap_or_default();
        if WITHOUT_TEXT.contains(&first) {
            return false;
        }
        if first == "subgraph" {
            // The library refuses this line without its end.
            let mut rest = Rest(self.0[first.len()..].to_owned());
            rest.without_subgraphs(graph);
            return rest.has_words();
        }
        let Ok(read) = mermaid_rs_renderer::parse_mermaid_strict(&format!(
            "flowchart LR\n{}",
            self.0
        )) else {
            // Only the end of a statement can stand on a line of its own.
            return true;
        };
        debug_assert_eq!(read.graph.kind, DiagramKind::Flowchart);
        let mut rest = Rest(self.0.to_owned());
        rest.without_labels(&read.graph);
        rest.without_names(&read.graph);
        if rest.0.contains(INVISIBLE) {
            rest.without_names(graph);
        }
        rest.has_words()
    }
}

/// What remains of a statement without the parts that the library read.
struct Rest(String);

impl Rest {
    fn without_labels(&mut self, graph: &Graph) {
        // bounded: the labels of one statement.
        let mut labels = graph
            .nodes
            .values()
            .filter(|node| node.label != node.id)
            .map(|node| &node.label)
            .chain(graph.edges.iter().filter_map(|edge| edge.label.as_ref()))
            .filter(|label| !label.is_empty())
            .collect::<Vec<_>>();
        labels.sort_by_key(|label| std::cmp::Reverse(label.len()));
        for label in labels {
            self.0 = self.0.replacen(label.as_str(), " ", 1);
        }
    }

    /// Remove the label and the name of the subgraph that this is.
    fn without_subgraphs(&mut self, graph: &Graph) {
        let mut remaining = self.0.clone();
        // The layout leaves out a subgraph without members.
        for part in graph.subgraphs.iter().filter(|part| !part.nodes.is_empty())
        {
            let mut rest = Self(self.0.replacen(part.label.as_str(), " ", 1));
            if let Some(name) = &part.id {
                rest.without_name(name);
            }
            if !rest.has_words() {
                remaining = rest.0;
                break;
            }
        }
        self.0 = remaining;
    }

    fn without_names(&mut self, graph: &Graph) {
        // bounded: the names of one capped diagram.
        let mut names = graph
            .nodes
            .keys()
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        for name in names {
            self.without_name(name);
        }
    }

    /// Remove `name` where it is not a part of a longer word.
    fn without_name(&mut self, name: &str) {
        let mut kept = String::with_capacity(self.0.len());
        let mut from = 0;
        while let Some(found) = self.0[from..].find(name) {
            let (start, end) = (from + found, from + found + name.len());
            let whole = !self.0[..start].ends_with(Self::in_word) &&
                !self.0[end..].starts_with(Self::in_word);
            kept.push_str(&self.0[from..start]);
            kept.push_str(if whole { " " } else { name });
            from = end;
        }
        kept.push_str(&self.0[from..]);
        self.0 = kept;
    }

    fn in_word(character: char) -> bool {
        character.is_alphanumeric() || character == '_'
    }

    /// Whether a word remains other than a class, the name of an arrow or
    /// the circle or cross at its end.
    fn has_words(&self) -> bool {
        let text = &self.0;
        let mut words = text
            .split(|character| !Self::in_word(character))
            .filter(|word| !word.is_empty());
        words.any(|word| {
            // `word` is a part of `text`.
            let start = word.as_ptr().addr() - text.as_ptr().addr();
            let (before, after) = (&text[..start], &text[start + word.len()..]);
            let class = before.ends_with(":::");
            let arrow_name = after.starts_with('@');
            let arrow_end = matches!(word, "o" | "x") &&
                (before.ends_with(['-', '=', '.']) ||
                    after.starts_with(['-', '=', '.']));
            !(class || arrow_name || arrow_end)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The statements of `code` that the library didn't read whole.
    fn lost(code: &str) -> Vec<&str> {
        let graph = mermaid_rs_renderer::parse_mermaid_strict(&format!(
            "flowchart LR\n{code}"
        ))
        .expect("a diagram")
        .graph;
        code.lines()
            .flat_map(Statement::of_line)
            .filter(|statement| statement.is_lost(&graph))
            .map(Statement::as_str)
            .collect()
    }

    #[test]
    fn a_statement_that_the_library_read_is_complete() {
        for code in [
            "A --> B --> C",
            "A[\"facts<br/>and files\"] --> B[\"two\\nlines\"]",
            "A[\"x & y\"] & C --> D & E",
            "A[\"a; b\"] --> B; C --> D;",
            "A -->|\"a --> b\"| B[\"c -- d\"]",
            "A -- some text --> B",
            "A -. why .-> B",
            "A == \"why\" ==> B",
            "A(\"f(x)\") --> B{\"ok?\"}",
            "A((round)) --- B>flag] --- C[(store)] --- D{{six}}",
            "A[\"\"] --> B",
            "A --o B\nB --x C\nC o--o D",
            "A:::warm --> B[Text]:::cold",
            "my-node --> other_node\nmy-node --> A",
            "A --> A",
            "A --> B %% say \"no\nB --> C\n%% it's",
            "A[\"50%% off\"] --> B",
            "A --> B\nA ~~~ B",
            "subgraph one [First part]\n A --> B\nend",
            "subgraph Second part\n direction TB\n A\nend",
            "subgraph \"Third part\"\n subgraph four[\"4\"]\n A\n end\nend",
            "A --> B\nclassDef warm fill:#fff\nclass A warm\nstyle B \
             fill:#eee\nlinkStyle 0 stroke:#000",
        ] {
            assert_eq!(lost(code), Vec::<&str>::new(), "{code}");
        }
    }

    /// The layout leaves out a subgraph that has no members.
    #[test]
    fn an_empty_subgraph_is_found() {
        assert_eq!(lost("A --> B\nsubgraph one [First part]\nend"), [
            "subgraph one [First part]"
        ]);
    }

    #[test]
    fn a_statement_that_lost_text_is_found() {
        for (code, statement) in [
            (
                "A[\"Kite] --> B[\"Tail\"]\nC --> D",
                "A[\"Kite] --> B[\"Tail\"]",
            ),
            (
                "A --> B; B -->|one| C -->|two| D",
                "B -->|one| C -->|two| D",
            ),
            (
                "A -- one --> B -- two --> C",
                "A -- one --> B -- two --> C",
            ),
            (
                "A -->|one| B --> C\nC --> A",
                "A -->|one| B --> C",
            ),
        ] {
            assert_eq!(lost(code), [statement], "{code}");
        }
    }
}
