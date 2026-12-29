//! Writes RDF 1.1 as Notation3 through `rdf-n3-codec`. Its prefixes are
//! declared with `@prefix`: the older N3 readers do not know the `PREFIX` that
//! RDF 1.1 added to Turtle.
use {
    super::{Prefixes, RdfCodecError, RdfSyntax},
    iri_rfc3987::Iri,
    rdf_n3_codec::{
        BlankNodeView,
        DatatypeOrigin,
        Dialect,
        FormulaId,
        Item,
        LiteralView,
        Statement,
        Term,
        WriteLimits,
    },
    rdf_structural_model::{self as model, LiteralFacets},
    std::num::NonZeroUsize,
    tokio::io::AsyncWrite,
};

const XSD_STRING: &str = "http://www.w3.org/2001/XMLSchema#string";

/// Writes the triples of one graph as an N3 document.
pub(super) struct N3Writer<W> {
    writer: rdf_n3_codec::N3Writer<W>,
    scope:  Iri<String>,
}

impl<W: AsyncWrite + Unpin> N3Writer<W> {
    /// Write to `sink`, declaring at most `most` of `prefixes`. Every blank
    /// node written must belong to `scope`.
    pub(super) async fn new(
        sink: W,
        scope: Iri<String>,
        held_bytes: NonZeroUsize,
        prefixes: &Prefixes,
        most: usize,
    ) -> Result<Self, RdfCodecError> {
        let limits = WriteLimits { held_bytes, prefixes: most };
        let mut writer = rdf_n3_codec::N3Writer::new(sink, limits)
            .with_dialect(Dialect::Current);
        for (label, namespace) in prefixes.turtle().take(most) {
            writer
                .write_prefix(&label, &namespace)
                .await
                .map_err(Self::invalid)?;
        }
        Ok(Self { writer, scope })
    }

    /// Write one triple of RDF 1.1.
    pub(super) async fn write(
        &mut self,
        triple: &model::Triple,
    ) -> Result<(), RdfCodecError> {
        let subject = match triple.subject() {
            model::Subject::Iri(iri) => Term::Iri(iri.into()),
            model::Subject::BlankNode(node) => {
                Self::blank_node(&self.scope, node)?
            },
            model::Subject::Extension(none) => match *none {},
        };
        let object = match triple.object() {
            model::Term::Iri(iri) => Term::Iri(iri.into()),
            model::Term::BlankNode(node) => {
                Self::blank_node(&self.scope, node)?
            },
            model::Term::Literal(literal) => Self::literal(literal)?,
            _ => {
                return Err(RdfCodecError::Unrepresentable(
                    "a triple term in N3",
                ));
            },
        };
        let predicate = Term::Iri(triple.predicate().into());
        self.writer
            .write_item(&Item::Statement(Statement::new(
                subject, predicate, object,
            )))
            .await
            .map_err(Self::invalid)
    }

    /// End the document and return the sink.
    pub(super) async fn finish(self) -> Result<W, RdfCodecError> {
        self.writer.finish().await.map_err(Self::invalid)
    }

    fn invalid(error: impl std::fmt::Display) -> RdfCodecError {
        RdfCodecError::invalid(RdfSyntax::N3, error)
    }

    fn blank_node<'a>(
        scope: &Iri<String>,
        node: &'a model::BlankNodeId,
    ) -> Result<Term<'a>, RdfCodecError> {
        if node.scope() != scope {
            return Err(RdfCodecError::Unrepresentable(
                "a blank node of another document",
            ));
        }
        Ok(Term::BlankNode(BlankNodeView::new(
            FormulaId::DOCUMENT,
            node.label(),
        )))
    }

    fn literal(literal: &model::Literal) -> Result<Term<'_>, RdfCodecError> {
        let lexical = literal.lexical();
        let datatype = literal.metadata().datatype();
        let view = match literal.metadata().facets() {
            LiteralFacets::None => {
                let origin = if datatype.as_str() == XSD_STRING {
                    DatatypeOrigin::Implied
                } else {
                    DatatypeOrigin::Written
                };
                LiteralView::typed(lexical, datatype.into(), origin)
            },
            LiteralFacets::Language(language) => {
                LiteralView::tagged(lexical, language, datatype.into())
            },
            LiteralFacets::Directional { .. } => {
                return Err(RdfCodecError::Unrepresentable(
                    "a base direction in RDF 1.1",
                ));
            },
        };
        Ok(Term::Literal(view))
    }
}
