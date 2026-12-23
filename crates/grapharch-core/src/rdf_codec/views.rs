//! Dataset quads as the line codec's borrowed views, so that exporting a
//! dataset copies no term. The dataset's terms are valid by construction and
//! are not validated again.
use {
    super::{RdfCodecError, TermBridge},
    iri_rfc3987::Iri,
    oxrdf::{BlankNode, GraphName, Literal, NamedNode, NamedOrBlankNode, Quad},
    rdf_line_codec::{
        BlankNodeView,
        GraphView,
        IriView,
        LanguageView,
        LiteralView,
        ObjectView,
        QuadView,
        SubjectView,
        TripleView,
    },
};

impl TermBridge {
    /// `quad` with its blank nodes in `scope`.
    pub(super) fn view<'a>(
        scope: &'a Iri<String>,
        quad: &'a Quad,
    ) -> Result<QuadView<'a>, RdfCodecError> {
        let iri = |node: &'a NamedNode| IriView::new_unchecked(node.as_str());
        let blank = |node: &'a BlankNode| {
            BlankNodeView::try_new(
                IriView::new_unchecked(scope.as_str()),
                node.as_str(),
            )
            .map_err(|_| RdfCodecError::Unrepresentable("a blank node label"))
        };
        let subject = match &quad.subject {
            NamedOrBlankNode::NamedNode(node) => SubjectView::Iri(iri(node)),
            NamedOrBlankNode::BlankNode(node) => {
                SubjectView::BlankNode(blank(node)?)
            },
        };
        let object = match &quad.object {
            oxrdf::Term::NamedNode(node) => ObjectView::Iri(iri(node)),
            oxrdf::Term::BlankNode(node) => ObjectView::BlankNode(blank(node)?),
            oxrdf::Term::Literal(literal) => {
                ObjectView::Literal(Self::literal_view(literal)?)
            },
        };
        let graph = match &quad.graph_name {
            GraphName::DefaultGraph => GraphView::Default,
            GraphName::NamedNode(node) => GraphView::Iri(iri(node)),
            GraphName::BlankNode(node) => GraphView::BlankNode(blank(node)?),
        };
        Ok(QuadView::new(
            TripleView::new(subject, iri(&quad.predicate), object),
            graph,
        ))
    }

    fn literal_view(
        literal: &Literal,
    ) -> Result<LiteralView<'_>, RdfCodecError> {
        if let Some(language) = literal.language() {
            return Ok(LiteralView::language_tagged(
                literal.value(),
                LanguageView::new_unchecked(language),
            ));
        }
        let datatype = literal.datatype();
        LiteralView::typed(
            literal.value(),
            IriView::new_unchecked(datatype.as_str()),
        )
        .map_err(|_| {
            RdfCodecError::Unrepresentable(
                "rdf:langString without a language tag",
            )
        })
    }
}
