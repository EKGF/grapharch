//! Where a file writes a Mermaid diagram. The collector states it, because
//! the retained Markdown of a page no longer has the lines of its file.
use {
    crate::{
        dataset::identity,
        diagnostics::SourceLocation,
        namespace::{RDF_TYPE, term},
        view::RevisionView,
    },
    anyhow::Result,
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::collections::BTreeMap,
};

/// The place of one diagram in the file of a fragment.
pub struct MermaidPlace(NamedNode);

impl MermaidPlace {
    /// The place where the file of `fragment` writes the diagram `asset`.
    pub fn of(fragment: &NamedNode, asset: &NamedNode) -> Self {
        Self(identity("mermaid-place", &[
            fragment.as_str(),
            asset.as_str(),
        ]))
    }

    /// The first place of each diagram in `text`, the whole `file` of
    /// `fragment`.
    pub fn quads(
        fragment: &NamedNode,
        file: &str,
        text: &str,
    ) -> Result<Vec<Quad>> {
        let mut quads = Vec::new(); // bounded: the fences of one capped file.
        for (diagram, line) in Fences::read(text).0 {
            let place = Self::of(fragment, &NamedNode::new(diagram)?).0;
            for (predicate, object) in [
                (
                    NamedNode::new_unchecked(RDF_TYPE),
                    Term::from(term("MermaidDiagram")),
                ),
                (term("derivedFrom"), fragment.clone().into()),
                (
                    term("sourceFile"),
                    Literal::new_simple_literal(file).into(),
                ),
                (
                    term("sourceLine"),
                    Literal::new_typed_literal(
                        line.to_string(),
                        oxrdf::vocab::xsd::POSITIVE_INTEGER,
                    )
                    .into(),
                ),
            ] {
                quads.push(Quad::new(
                    place.clone(),
                    predicate,
                    object,
                    GraphName::DefaultGraph,
                ));
            }
        }
        Ok(quads)
    }

    /// The file and line that the collector stated, if any.
    pub async fn read(
        &self,
        view: &RevisionView,
    ) -> Result<Option<SourceLocation>> {
        let Some(file) = self.text(view, "sourceFile").await? else {
            return Ok(None);
        };
        Ok(Some(
            match self.text(view, "sourceLine").await? {
                Some(line) => SourceLocation::line(file, line.parse()?),
                None => SourceLocation::file(file),
            },
        ))
    }

    async fn text(
        &self,
        view: &RevisionView,
        property: &str,
    ) -> Result<Option<String>> {
        Ok(
            match view.objects(&self.0, property).await?.next().await? {
                Some(row) => {
                    match &row["value"] {
                        Term::Literal(value) => Some(value.value().to_owned()),
                        _ => None,
                    }
                },
                None => None,
            },
        )
    }
}

/// The diagrams of a file, by the one-based line of their first fence. Fences
/// are found by line, not by parsing Markdown: containers such as admonitions
/// become Markdown only later in collection.
// bounded: the fences of one capped file.
struct Fences(BTreeMap<String, u32>);

impl Fences {
    fn read(text: &str) -> Self {
        let mut found = BTreeMap::new(); // bounded: as the type.
        let mut lines = (1u32..).zip(text.lines());
        while let Some((number, line)) = lines.next() {
            let Some(fence) = Fence::open(line) else {
                continue
            };
            let mut code = String::new();
            for (_, line) in lines.by_ref() {
                if fence.closes(line) {
                    break;
                }
                code.push_str(fence.content(line));
                code.push('\n');
            }
            if fence.mermaid {
                found.entry(super::id(&code)).or_insert(number);
            }
        }
        Self(found)
    }
}

/// An opening code fence.
struct Fence<'a> {
    /// The width of what precedes the fence: indentation, quotes or a list
    /// marker.
    indent:  usize,
    /// The backticks or tildes.
    marker:  &'a str,
    mermaid: bool,
}

impl<'a> Fence<'a> {
    fn open(line: &'a str) -> Option<Self> {
        let start = line.find(['`', '~'])?;
        if !line[..start].chars().all(|character| {
            character.is_ascii_digit() || " \t>-*+.)".contains(character)
        }) {
            return None;
        }
        let rest = &line[start..];
        let end = rest
            .find(|character| !rest.starts_with(character))
            .unwrap_or(rest.len());
        // Backticks after the first run make it a code span, not a fence.
        let span = rest.starts_with('`') && rest[end..].contains('`');
        (end >= 3 && !span).then(|| {
            Self {
                indent:  start,
                marker:  &rest[..end],
                mermaid: rest[end..].trim() == "mermaid",
            }
        })
    }

    fn closes(&self, line: &str) -> bool {
        let line = line.trim_matches([' ', '\t', '>']);
        line.starts_with(self.marker) &&
            line.chars()
                .all(|character| self.marker.starts_with(character))
    }

    /// `line` without what precedes the fence.
    fn content<'b>(&self, line: &'b str) -> &'b str {
        let before = line
            .bytes()
            .take(self.indent)
            .take_while(|byte| b" \t>".contains(byte))
            .count();
        &line[before..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, code: &str) -> Option<u32> {
        Fences::read(text).0.get(&crate::mermaid::id(code)).copied()
    }

    #[test]
    fn a_fence_is_found_after_frontmatter_and_inside_containers() {
        let text = "---\ntitle: Boats\n---\n\n```mermaid\na\n b\n```\n\n!!! \
                    note\n\n    ```mermaid\n    c\n      d\n    ```\n\n> \
                    ```mermaid\n> e\n> ```\n\n- ~~~mermaid\n  f\n  ~~~\n";
        assert_eq!(line(text, "a\n b\n"), Some(5));
        assert_eq!(line(text, "c\n  d\n"), Some(12));
        assert_eq!(line(text, "e\n"), Some(17));
        assert_eq!(line(text, "f\n"), Some(21));
    }

    #[test]
    fn a_fence_inside_another_is_text_and_the_first_of_two_counts() {
        let text = [
            "```span```",
            "````markdown",
            "```mermaid",
            "x",
            "```",
            "````",
            "```mermaid",
            "y",
            "```",
            "```mermaid",
            "y",
            "```",
        ]
        .join("\n");
        assert_eq!(line(&text, "x\n"), None);
        assert_eq!(line(&text, "y\n"), Some(7));
    }
}
