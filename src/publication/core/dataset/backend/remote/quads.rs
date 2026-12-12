//! RDF4J statement reads within a transaction.
//!
//! RDF4J reads statements by a pattern carried in the request URI, which the
//! HTTP client caps at 64 KiB. A pattern term longer than
//! `StatementPattern::TERM_IN_URI_LIMIT`, such as a long literal, is
//! matched against the statements of the rest of the pattern instead of
//! being sent.
use {
    super::{reader::SessionReader, session::RemoteSession},
    crate::publication::core::{dataset::backend::Quads, sparql::http_error},
    oxrdf::{GraphNameRef, NamedNodeRef, NamedOrBlankNodeRef, Quad, TermRef},
    oxrdfio::{RdfFormat, RdfParser},
    std::io,
};

/// A statement position, named by its RDF4J request parameter.
#[derive(Clone, Copy)]
enum Position {
    Subject,
    Predicate,
    Object,
    Context,
}

impl Position {
    fn parameter(self) -> &'static str {
        match self {
            Self::Subject => "subj",
            Self::Predicate => "pred",
            Self::Object => "obj",
            Self::Context => "context",
        }
    }

    /// The term of `quad` at this position, encoded as RDF4J reads it.
    fn encode(self, quad: &Quad) -> String {
        match self {
            Self::Subject => quad.subject.to_string(),
            Self::Predicate => quad.predicate.to_string(),
            Self::Object => quad.object.to_string(),
            Self::Context => Self::context(quad.graph_name.as_ref()),
        }
    }

    fn context(graph: GraphNameRef<'_>) -> String {
        if graph == GraphNameRef::DefaultGraph {
            "null".into()
        } else {
            graph.to_string()
        }
    }
}

/// One bound pattern position and its term encoded as RDF4J reads it.
struct PatternTerm {
    position: Position,
    encoded:  String,
}

impl PatternTerm {
    fn new(position: Position, encoded: String) -> Self {
        Self { position, encoded }
    }

    fn fits_in_uri(&self) -> bool {
        self.encoded.len() <= StatementPattern::TERM_IN_URI_LIMIT
    }
}

/// A statement pattern split into the terms sent in the request URI and the
/// terms too long for it, which are matched on the returned statements.
pub(super) struct StatementPattern {
    // bounded: at most the four positions of a quad.
    sent:    Vec<PatternTerm>,
    // bounded: at most the four positions of a quad.
    matched: Vec<PatternTerm>,
}

impl StatementPattern {
    /// The longest N-Triples term sent in the request URI.
    const TERM_IN_URI_LIMIT: usize = 4096;

    pub(super) fn new(
        s: Option<NamedOrBlankNodeRef<'_>>,
        p: Option<NamedNodeRef<'_>>,
        o: Option<TermRef<'_>>,
        g: Option<GraphNameRef<'_>>,
    ) -> Self {
        let terms = [
            s.map(|v| PatternTerm::new(Position::Subject, v.to_string())),
            p.map(|v| PatternTerm::new(Position::Predicate, v.to_string())),
            o.map(|v| PatternTerm::new(Position::Object, v.to_string())),
            g.map(|v| {
                PatternTerm::new(Position::Context, Position::context(v))
            }),
        ];
        let (sent, matched) = terms
            .into_iter()
            .flatten()
            .partition(PatternTerm::fits_in_uri);
        Self { sent, matched }
    }

    /// The request URI parameters of the terms that fit in it.
    pub(super) fn parameters(&self) -> Vec<(&'static str, &str)> {
        self.sent
            .iter()
            .map(|term| (term.position.parameter(), term.encoded.as_str()))
            .collect()
    }

    /// Whether `quad` has every term that was too long to send.
    pub(super) fn matches(&self, quad: &Quad) -> bool {
        self.matched
            .iter()
            .all(|term| term.position.encode(quad) == term.encoded)
    }
}

impl RemoteSession {
    pub fn quads_for_pattern(
        &self,
        s: Option<NamedOrBlankNodeRef<'_>>,
        p: Option<NamedNodeRef<'_>>,
        o: Option<TermRef<'_>>,
        g: Option<GraphNameRef<'_>>,
    ) -> Quads<'static> {
        let pattern = StatementPattern::new(s, p, o, g);
        let result = (|| -> io::Result<_> {
            self.flush()?;
            let response = self
                .request("GET")?
                .query(&pattern.parameters())
                .header("Accept", "application/n-quads")
                .send()
                .map_err(http_error)?;
            let reader = SessionReader::expecting(
                response,
                "application/n-quads",
                "RDF4J statements response must preserve contexts as N-Quads",
                self,
            )?;
            Ok(RdfParser::from_format(RdfFormat::NQuads).for_reader(reader))
        })();
        match result {
            Ok(parser) => {
                Box::new(
                    parser.map(|q| q.map_err(io::Error::other)).filter(
                        move |q| {
                            q.as_ref().map_or(true, |q| pattern.matches(q))
                        },
                    ),
                )
            },
            Err(e) => Box::new(std::iter::once(Err(e))),
        }
    }
}

#[cfg(test)]
#[path = "quads_tests.rs"]
mod tests;
