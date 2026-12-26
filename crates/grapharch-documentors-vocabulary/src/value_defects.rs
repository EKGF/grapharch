//! Values of a term that are shown, but not as their source meant them.
use {
    super::shacl_queries::QUERY_TEXT,
    grapharch_core::{
        diagnostics::Severity,
        markdown_escape::escape,
        temporal::TemporalLiteral,
    },
    oxrdf::{Literal, NamedNode, NamedNodeRef, Term, vocab::rdfs},
    std::collections::BTreeSet,
};

/// Predicates whose value is text; a resource as their value says nothing.
/// The other documentation properties may lead to a resource.
const TEXT: [NamedNodeRef<'_>; 9] = [
    rdfs::LABEL,
    rdfs::COMMENT,
    NamedNodeRef::new_unchecked(
        "http://www.w3.org/2004/02/skos/core#prefLabel",
    ),
    NamedNodeRef::new_unchecked("http://purl.org/dc/terms/title"),
    NamedNodeRef::new_unchecked("http://www.w3.org/ns/shacl#name"),
    NamedNodeRef::new_unchecked("http://www.w3.org/ns/shacl#description"),
    NamedNodeRef::new_unchecked("http://www.w3.org/ns/shacl#message"),
    QUERY_TEXT[0],
    QUERY_TEXT[1],
];

/// What is wrong with the values of one term.
#[derive(Default)]
pub(crate) struct ValueDefects {
    /// Whether an anonymous value contains itself.
    cycle:    bool,
    /// Whether an RDF collection is not a list.
    list:     bool,
    // bounded: the predicates of TEXT.
    not_text: BTreeSet<String>,
    /// The first date that cannot be read.
    date:     Option<String>,
    /// Why the class diagram is not drawn.
    diagram:  Option<String>,
}

/// One quality issue of a term.
pub(crate) struct TermIssue {
    pub(crate) severity: Severity,
    pub(crate) code:     &'static str,
    pub(crate) message:  String,
}

impl ValueDefects {
    pub(crate) fn cyclic(&mut self) { self.cycle = true; }

    pub(crate) fn malformed_list(&mut self) { self.list = true; }

    pub(crate) fn without_diagram(&mut self, reason: &anyhow::Error) {
        self.diagram = Some(format!("{reason:#}"));
    }

    /// The Markdown value of `literal`: a typed date or date-time reads as a
    /// date and keeps its exact lexical form; every other literal, and a date
    /// that cannot be read, is shown as it is written.
    pub(crate) fn literal(&mut self, literal: &Literal) -> String {
        match TemporalLiteral::from_literal(literal) {
            Ok(Some(date)) => return date.markdown(),
            Ok(None) => {},
            Err(error) => {
                self.date.get_or_insert_with(|| format!("{error:#}"));
            },
        }
        escape(literal.value())
    }

    /// Check that `value` is text when `predicate` needs text.
    pub(crate) fn check(&mut self, predicate: &NamedNode, value: &Term) {
        if !matches!(value, Term::Literal(_)) &&
            TEXT.contains(&predicate.as_ref())
        {
            self.not_text.insert(predicate.to_string());
        }
    }

    /// One issue per kind of defect of `subject`.
    pub(crate) fn issues(&self, subject: &NamedNode) -> Vec<TermIssue> {
        let mut issues = Vec::new(); // bounded: one per kind.
        if self.cycle {
            issues.push(TermIssue {
                severity: Severity::Warning,
                code:     "rdf-cyclic-value",
                message:  format!(
                    "{subject}: an anonymous value contains itself; it is \
                     shown once, and marked where it would repeat"
                ),
            });
        }
        if self.list {
            issues.push(TermIssue {
                severity: Severity::Error,
                code:     "rdf-malformed-list",
                message:  format!(
                    "{subject}: a list cell does not have exactly one \
                     rdf:first and one rdf:rest that is a cell or rdf:nil; \
                     the items before it are shown, and then the statements \
                     of the cell"
                ),
            });
        }
        if !self.not_text.is_empty() {
            let predicates: Vec<_> =
                self.not_text.iter().map(String::as_str).collect(); // bounded: TEXT.
            issues.push(TermIssue {
                severity: Severity::Error,
                code:     "rdf-value-not-text",
                message:  format!(
                    "{subject}: the value of {} is a resource instead of \
                     text; it is shown as one of the term's facts only",
                    predicates.join(" and ")
                ),
            });
        }
        if let Some(reason) = &self.date {
            issues.push(TermIssue {
                severity: Severity::Warning,
                code:     "rdf-unreadable-date",
                message:  format!(
                    "{subject}: a date is shown as it is written: {reason}"
                ),
            });
        }
        if let Some(reason) = &self.diagram {
            issues.push(TermIssue {
                severity: Severity::Error,
                code:     "class-diagram-omitted",
                message:  format!(
                    "{subject}: the class diagram is not drawn: {reason}"
                ),
            });
        }
        issues
    }
}
