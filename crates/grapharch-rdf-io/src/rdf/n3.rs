//! Notation3 through `rdf-n3-codec`. Only the RDF of an N3 document enters
//! the dataset. What RDF lacks is a document error: variables, formulas, and
//! literals or blank nodes where RDF does not allow them. A statement in a
//! formula is quoted, not stated, so it must not become one of the dataset.
use {
    super::{RdfCodecError, RdfSyntax, ReadBounds},
    iri_rfc3987::Iri,
    rdf_n3_codec::{Item, N3Term, ReadError, ReadLimits, Statement, Term},
    rdf_structural_model as model,
    tokio::io::AsyncRead,
};

/// Reads one N3 document as triples of the default graph.
pub(super) struct N3Reader<R: AsyncRead + Unpin> {
    reader: rdf_n3_codec::N3Reader<R>,
    scope:  Iri<String>,
}

impl<R: AsyncRead + Unpin> N3Reader<R> {
    /// Read `input` with `base`, which also scopes its blank nodes.
    pub(super) fn new(input: R, base: Iri<String>, bounds: ReadBounds) -> Self {
        let limits = ReadLimits {
            token_bytes: bounds.item_bytes,
            prefixes:    bounds.prefixes,
        };
        Self {
            scope:  base.clone(),
            reader: rdf_n3_codec::N3Reader::new(input, limits)
                .with_base(base)
                .with_nesting_limit(bounds.depth.get()),
        }
    }

    /// The next statement, or `None` at the end of the document.
    pub(super) async fn next(
        &mut self,
    ) -> Result<Option<model::Triple>, RdfCodecError> {
        match self.reader.lend_item().await {
            Ok(None) => Ok(None),
            Ok(Some(Item::Statement(statement))) => {
                Self::triple(&statement, &self.scope).map(Some)
            },
            Ok(Some(Item::Quantifier(quantifier))) => {
                let variable = Term::Variable(quantifier.variable);
                Err(Self::not_rdf(variable, "term"))
            },
            Ok(Some(Item::FormulaStart { .. } | Item::FormulaEnd { .. })) => {
                Err(Self::not_rdf("a formula { … }", "term"))
            },
            Err(ReadError::Io(error)) => Err(RdfCodecError::Io(error)),
            Err(error) => Err(Self::invalid(error)),
        }
    }

    /// The prefixes declared so far, with their namespaces.
    pub(super) fn prefixes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.reader.prefixes().iter().map(|binding| {
            (
                binding.label().as_str(),
                binding.namespace().as_str(),
            )
        })
    }

    fn invalid(error: impl std::fmt::Display) -> RdfCodecError {
        RdfCodecError::invalid(RdfSyntax::N3, error)
    }

    fn not_rdf(term: impl std::fmt::Display, role: &str) -> RdfCodecError {
        Self::invalid(format!("{term} is not an RDF {role}"))
    }

    fn triple(
        statement: &Statement<'_>,
        scope: &Iri<String>,
    ) -> Result<model::Triple, RdfCodecError> {
        let owned =
            |term: Term<'_>| term.to_generalized(scope).map_err(Self::invalid);
        let subject = match owned(statement.subject)? {
            N3Term::Iri(iri) => model::Subject::Iri(iri),
            N3Term::BlankNode(node) => model::Subject::BlankNode(node),
            _ => return Err(Self::not_rdf(statement.subject, "subject")),
        };
        let N3Term::Iri(predicate) = owned(statement.predicate)? else {
            return Err(Self::not_rdf(statement.predicate, "predicate"));
        };
        let object = match owned(statement.object)? {
            N3Term::Iri(iri) => model::Term::Iri(iri),
            N3Term::BlankNode(node) => model::Term::BlankNode(node),
            N3Term::Literal(literal) => model::Term::Literal(literal),
            _ => return Err(Self::not_rdf(statement.object, "object")),
        };
        Ok(model::Triple::new(subject, predicate, object))
    }
}
