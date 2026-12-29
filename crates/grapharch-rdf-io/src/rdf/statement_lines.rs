//! The lines of a document that have certain statements.
use {
    super::{
        QuadReader,
        RdfCodecError,
        RdfSyntax,
        ReadBounds,
        failed_line::LineByLine,
    },
    oxrdf::{Literal, NamedNode, NamedOrBlankNode, Term},
    std::sync::atomic::{AtomicUsize, Ordering},
};

/// A statement with a text, whose line is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextStatement {
    pub subject:   NamedNode,
    pub predicate: NamedNode,
    pub text:      Literal,
}

/// A part of a statement as a document writes it, as far as that is certain:
/// a name can start with a prefix, and a text can continue with an escape.
#[derive(Clone, Copy, Debug)]
struct Written<'a> {
    text:  &'a str,
    /// The end of an identifier.
    name:  bool,
    /// Nothing of it follows.
    whole: bool,
}

impl<'a> Written<'a> {
    fn name(node: &'a NamedNode) -> Self {
        let text = node.as_str().rsplit(['#', '/', ':']).next();
        Self {
            text:  text.unwrap_or_default(),
            name:  true,
            whole: true,
        }
    }

    fn text(value: &'a str) -> Self {
        let start = value.trim_start();
        let end = start
            .find(['\n', '\r', '\t', '"', '\'', '\\', '&', '<'])
            .unwrap_or(start.len());
        Self {
            text:  &start[..end],
            name:  false,
            whole: end == start.len(),
        }
    }

    /// Where it is first in `document` from `from` on.
    fn find(self, document: &str, from: usize) -> Option<usize> {
        if self.text.is_empty() {
            return None;
        }
        document[from..]
            .match_indices(self.text)
            .map(|(at, _)| from + at)
            .find(|at| {
                let before = document[..*at].chars().next_back();
                let after = document[at + self.text.len()..].chars().next();
                let apart = |next: Option<char>| {
                    next.is_none_or(|c| !c.is_alphanumeric() && c != '_')
                };
                (!self.whole || apart(after)) &&
                    if self.name {
                        before.is_some_and(|c| {
                            matches!(c, '#' | '/' | ':' | '<' | '"')
                        })
                    } else {
                        apart(before)
                    }
            })
    }
}

impl TextStatement {
    /// Where this statement has its object in `block`, a part of a document
    /// that has the whole description of the subject.
    fn place(&self, block: &str) -> Option<usize> {
        const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
        let object = Written::text(self.text.value());
        let after_names = || {
            let subject = Written::name(&self.subject);
            let mut at = subject.find(block, 0)? + subject.text.len();
            if self.predicate.as_str() != TYPE {
                let predicate = Written::name(&self.predicate);
                at = predicate.find(block, at)? + predicate.text.len();
            }
            object.find(block, at)
        };
        after_names().or_else(|| self.only_place(block))
    }

    /// Where its object is in `document`, if it is there once.
    fn only_place(&self, document: &str) -> Option<usize> {
        let object = Written::text(self.text.value());
        let at = object.find(document, 0)?;
        object
            .find(document, at + object.text.len())
            .is_none()
            .then_some(at)
    }
}

/// Finds statements in the text of a document, which the codecs do not do.
pub struct StatementLines;

impl StatementLines {
    /// The line of `document`, counted from one, that has each of `wanted`,
    /// where that is certain.
    pub async fn of(
        document: &[u8],
        syntax: RdfSyntax,
        base: &str,
        bounds: ReadBounds,
        wanted: &[TextStatement],
    ) -> Result<Vec<Option<usize>>, RdfCodecError> {
        let read = AtomicUsize::new(0);
        // The lines that the parser read for each statement: it reads the
        // whole description of a subject, and possibly one line more.
        let mut found: Vec<Option<(usize, usize)>> = vec![None; wanted.len()]; // bounded: `wanted`.
        let mut reader = QuadReader::new(
            LineByLine::new(document, &read),
            syntax,
            base,
            bounds,
        )?;
        let mut before = 0;
        let mut reached = 0;
        while let Some(quad) = reader.next_quad().await? {
            let now = read.load(Ordering::Relaxed);
            if now != reached {
                (before, reached) = (reached, now);
            }
            let (NamedOrBlankNode::NamedNode(subject), Term::Literal(text)) =
                (&quad.subject, &quad.object)
            else {
                continue;
            };
            for (statement, lines) in wanted.iter().zip(&mut found) {
                if lines.is_none() &&
                    statement.subject == *subject &&
                    statement.predicate == quad.predicate &&
                    statement.text == *text
                {
                    *lines = Some((before, reached));
                }
            }
        }
        drop(reader);
        let Ok(document) = str::from_utf8(document) else {
            return Ok(vec![None; wanted.len()]); // bounded: `wanted`.
        };
        let mut starts = vec![0]; // bounded: `document`.
        starts.extend(document.match_indices('\n').map(|(at, _)| at + 1));
        let start =
            |line: usize| starts.get(line).copied().unwrap_or(document.len());
        // In these the names and their order say little.
        let free = matches!(
            syntax,
            RdfSyntax::JsonLd | RdfSyntax::HtmlRdfa | RdfSyntax::XhtmlRdfa
        );
        Ok(wanted
            .iter()
            .zip(found)
            .map(|(statement, lines)| {
                let (before, reached) = lines?;
                let at = if free {
                    statement.only_place(document)?
                } else {
                    let from = start(before.saturating_sub(1));
                    from + statement.place(&document[from..start(reached)])?
                };
                Some(starts.partition_point(|start| *start <= at))
            })
            .collect()) // bounded: `wanted`.
    }
}
