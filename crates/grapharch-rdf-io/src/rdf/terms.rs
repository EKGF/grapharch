//! The one translation between the Legra RDF structural model, which the
//! codecs read and write, and the Oxigraph terms of the shared dataset.
use {
    super::RdfCodecError,
    iri_rfc3987::Iri,
    oxrdf::{BlankNode, GraphName, Literal, NamedNode, NamedOrBlankNode, Quad},
    rdf_structural_model as model,
    sha2::{Digest, Sha256},
};

const XSD_STRING: &str = "http://www.w3.org/2001/XMLSchema#string";
const RDF_LANG_STRING: &str =
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#langString";

/// The scope of the blank nodes of the dataset itself.
const DATASET_SCOPE: &str = "urn:grapharch:dataset";

/// How a model blank node is named in the dataset.
#[derive(Clone, Copy)]
enum BlankNaming {
    /// By a digest of its scope and label: a document's node.
    Digest,
    /// By its label: a node of the dataset itself. One of another scope, such
    /// as a node that a reasoner made, is named by its digest.
    Label,
}

impl BlankNaming {
    fn name(
        self,
        node: &model::BlankNodeId,
    ) -> Result<BlankNode, RdfCodecError> {
        match self {
            Self::Label if node.scope().as_str() == DATASET_SCOPE => {
                BlankNode::new(node.label()).map_err(|_| {
                    RdfCodecError::Unrepresentable("a blank node label")
                })
            },
            Self::Digest | Self::Label => Ok(TermBridge::blank(node)),
        }
    }
}

/// Translates terms of one document. Blank nodes keep their identity within
/// the document: equal scoped labels become equal dataset blank nodes, and
/// labels of different scopes never meet.
#[derive(Clone, Debug)]
pub struct TermBridge {
    scope: Iri<String>,
}

impl TermBridge {
    /// A bridge for the document whose blank nodes live in `scope`.
    pub fn new(scope: Iri<String>) -> Self { Self { scope } }

    /// A bridge for statements of the dataset itself. [`Self::labelled_quad`]
    /// gives them back with the same blank nodes.
    pub fn of_dataset() -> Self {
        Self::new(
            Iri::parse_owned(DATASET_SCOPE.to_owned())
                .expect("the scope is an IRI"),
        )
    }

    /// The blank-node scope of the document.
    pub fn scope(&self) -> &Iri<String> { &self.scope }

    /// A model IRI as a dataset named node.
    pub fn named(iri: &Iri<String>) -> NamedNode {
        NamedNode::new_unchecked(iri.as_str())
    }

    /// A model blank node as a dataset blank node: a stable digest of its
    /// scope and label, so labels of different scopes stay apart.
    pub fn blank(node: &model::BlankNodeId) -> BlankNode {
        let mut hash = Sha256::new();
        hash.update(node.scope().as_str().as_bytes());
        hash.update([0]);
        hash.update(node.label().as_bytes());
        let digest = hash.finalize();
        let mut id = [0u8; 16];
        id.copy_from_slice(&digest[..16]);
        BlankNode::new_from_unique_id(u128::from_be_bytes(id))
    }

    fn subject(
        subject: &model::Subject,
        naming: BlankNaming,
    ) -> Result<NamedOrBlankNode, RdfCodecError> {
        Ok(match subject {
            model::Subject::Iri(iri) => Self::named(iri).into(),
            model::Subject::BlankNode(node) => naming.name(node)?.into(),
            model::Subject::Extension(never) => match *never {},
        })
    }

    fn literal(literal: &model::Literal) -> Result<Literal, RdfCodecError> {
        let metadata = literal.metadata();
        Ok(match metadata.facets() {
            model::LiteralFacets::None
                if metadata.datatype().as_str() == XSD_STRING =>
            {
                Literal::new_simple_literal(literal.lexical())
            },
            model::LiteralFacets::None => {
                Literal::new_typed_literal(
                    literal.lexical(),
                    Self::named(metadata.datatype()),
                )
            },
            model::LiteralFacets::Language(language) => {
                Literal::new_language_tagged_literal(
                    literal.lexical(),
                    language.as_str(),
                )
                .map_err(|_| {
                    RdfCodecError::Unrepresentable("invalid language tag")
                })?
            },
            model::LiteralFacets::Directional { .. } => {
                return Err(RdfCodecError::Unrepresentable(
                    "an RDF 1.2 directional language-tagged literal",
                ))
            },
        })
    }

    fn object(
        term: &model::Term,
        naming: BlankNaming,
    ) -> Result<oxrdf::Term, RdfCodecError> {
        Ok(match term {
            model::Term::Iri(iri) => Self::named(iri).into(),
            model::Term::BlankNode(node) => naming.name(node)?.into(),
            model::Term::Literal(literal) => Self::literal(literal)?.into(),
            model::Term::Triple(_) => {
                return Err(RdfCodecError::Unrepresentable(
                    "an RDF 1.2 triple term",
                ))
            },
            model::Term::Extension(never) => match *never {},
        })
    }

    fn graph(
        graph: &model::GraphName,
        naming: BlankNaming,
    ) -> Result<GraphName, RdfCodecError> {
        Ok(match graph {
            model::GraphName::Default => GraphName::DefaultGraph,
            model::GraphName::Iri(iri) => Self::named(iri).into(),
            model::GraphName::BlankNode(node) => naming.name(node)?.into(),
            model::GraphName::Extension(never) => match *never {},
        })
    }

    fn triple(
        triple: &model::Triple,
        graph: GraphName,
        naming: BlankNaming,
    ) -> Result<Quad, RdfCodecError> {
        Ok(Quad::new(
            Self::subject(triple.subject(), naming)?,
            Self::named(triple.predicate()),
            Self::object(triple.object(), naming)?,
            graph,
        ))
    }

    /// A model triple in `graph` as a dataset quad.
    pub fn quad_of_triple(
        triple: &model::Triple,
        graph: GraphName,
    ) -> Result<Quad, RdfCodecError> {
        Self::triple(triple, graph, BlankNaming::Digest)
    }

    /// A model quad as a dataset quad.
    pub fn quad(quad: &model::Quad) -> Result<Quad, RdfCodecError> {
        Self::quad_named(quad, BlankNaming::Digest)
    }

    /// A model quad read from the dataset's own statements, whose blank
    /// nodes keep their labels.
    pub fn labelled_quad(quad: &model::Quad) -> Result<Quad, RdfCodecError> {
        Self::quad_named(quad, BlankNaming::Label)
    }

    /// A model triple of the dataset's own statements in `graph`, whose blank
    /// nodes keep their labels.
    pub fn labelled_triple(
        triple: &model::Triple,
        graph: GraphName,
    ) -> Result<Quad, RdfCodecError> {
        Self::triple(triple, graph, BlankNaming::Label)
    }

    /// A model term of the dataset's own statements, whose blank nodes keep
    /// their labels.
    pub fn labelled_term(
        term: &model::Term,
    ) -> Result<oxrdf::Term, RdfCodecError> {
        Self::object(term, BlankNaming::Label)
    }

    /// A graph of the dataset as a model graph.
    pub fn model_graph(
        node: &NamedNode,
    ) -> Result<model::GraphName, RdfCodecError> {
        Ok(model::GraphName::Iri(Self::iri(node)?))
    }

    fn quad_named(
        quad: &model::Quad,
        naming: BlankNaming,
    ) -> Result<Quad, RdfCodecError> {
        let graph = Self::graph(quad.graph(), naming)?;
        Self::triple(quad.triple(), graph, naming)
    }

    // Dataset terms to model terms, for the writers.

    fn iri(node: &NamedNode) -> Result<Iri<String>, RdfCodecError> {
        Iri::parse_owned(node.as_str().to_owned()).map_err(|_| {
            RdfCodecError::Unrepresentable("an IRI outside RFC 3987")
        })
    }

    fn model_blank(
        &self,
        node: &BlankNode,
    ) -> Result<model::BlankNodeId, RdfCodecError> {
        model::BlankNodeId::try_new(
            self.scope.clone(),
            node.as_str().to_owned(),
        )
        .map_err(|_| RdfCodecError::Unrepresentable("a blank node label"))
    }

    fn model_subject(
        &self,
        subject: &NamedOrBlankNode,
    ) -> Result<model::Subject, RdfCodecError> {
        Ok(match subject {
            NamedOrBlankNode::NamedNode(node) => {
                model::Subject::Iri(Self::iri(node)?)
            },
            NamedOrBlankNode::BlankNode(node) => {
                model::Subject::BlankNode(self.model_blank(node)?)
            },
        })
    }

    fn model_literal(
        literal: &Literal,
    ) -> Result<model::Literal, RdfCodecError> {
        if let Some(language) = literal.language() {
            let tag = model::LanguageTag::try_new(language.to_owned())
                .map_err(|_| {
                    RdfCodecError::Unrepresentable("invalid language tag")
                })?;
            return Ok(model::Literal::language_tagged(
                literal.value(),
                tag,
            ))
        }
        let datatype = literal.datatype();
        if datatype.as_str() == RDF_LANG_STRING {
            return Err(RdfCodecError::Unrepresentable(
                "rdf:langString without a language tag",
            ))
        }
        model::Literal::typed(
            literal.value(),
            Self::iri(&datatype.into_owned())?,
        )
        .map_err(|_| RdfCodecError::Unrepresentable("a typed literal"))
    }

    fn model_object(
        &self,
        term: &oxrdf::Term,
    ) -> Result<model::Term, RdfCodecError> {
        Ok(match term {
            oxrdf::Term::NamedNode(node) => model::Term::Iri(Self::iri(node)?),
            oxrdf::Term::BlankNode(node) => {
                model::Term::BlankNode(self.model_blank(node)?)
            },
            oxrdf::Term::Literal(literal) => {
                model::Term::Literal(Self::model_literal(literal)?)
            },
        })
    }

    /// A dataset quad's triple as a model triple.
    pub fn model_triple(
        &self,
        quad: &Quad,
    ) -> Result<model::Triple, RdfCodecError> {
        Ok(model::Triple::new(
            self.model_subject(&quad.subject)?,
            Self::iri(&quad.predicate)?,
            self.model_object(&quad.object)?,
        ))
    }

    /// A dataset quad as a model quad.
    pub fn model_quad(
        &self,
        quad: &Quad,
    ) -> Result<model::Quad, RdfCodecError> {
        let graph = match &quad.graph_name {
            GraphName::DefaultGraph => model::GraphName::Default,
            GraphName::NamedNode(node) => {
                model::GraphName::Iri(Self::iri(node)?)
            },
            GraphName::BlankNode(node) => {
                model::GraphName::BlankNode(self.model_blank(node)?)
            },
        };
        Ok(model::Quad::new(self.model_triple(quad)?, graph))
    }
}
