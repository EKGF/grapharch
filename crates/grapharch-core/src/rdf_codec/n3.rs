//! Notation3, the one syntax no Legra codec reads. This module is the only
//! place GraphArch uses a third-party RDF parser itself: `oxttl`, the
//! Oxigraph project's Turtle family parser. Only the RDF subset of N3 enters
//! the dataset; variables, and literals or blank nodes where RDF does not
//! allow them, are document errors.
use {
    super::{RdfCodecError, RdfSyntax},
    oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term},
    oxttl::{
        TurtleParseError,
        n3::{N3Parser, N3Quad, N3Term, TokioAsyncReaderN3Parser},
    },
    tokio::io::{AsyncRead, BufReader},
};

/// Reads one N3 document as dataset quads.
pub(super) struct N3Reader<R: AsyncRead + Unpin> {
    parser: TokioAsyncReaderN3Parser<BufReader<R>>,
}

impl<R: AsyncRead + Unpin> N3Reader<R> {
    pub(super) fn new(input: R, base: &str) -> Result<Self, RdfCodecError> {
        Ok(Self {
            parser: N3Parser::new()
                .with_base_iri(base)
                .map_err(Self::invalid)?
                .for_tokio_async_reader(BufReader::new(input)),
        })
    }

    /// The next statement, or `None` at the end of the document.
    pub(super) async fn next(&mut self) -> Result<Option<Quad>, RdfCodecError> {
        match self.parser.next().await {
            None => Ok(None),
            Some(Ok(quad)) => Self::quad(quad).map(Some),
            Some(Err(TurtleParseError::Io(error))) => {
                Err(RdfCodecError::Io(error))
            },
            Some(Err(error)) => Err(Self::invalid(error)),
        }
    }

    /// The prefixes declared so far, with their namespaces.
    pub(super) fn prefixes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.parser.prefixes()
    }

    fn invalid(error: impl std::fmt::Display) -> RdfCodecError {
        RdfCodecError::invalid(RdfSyntax::N3, error)
    }

    fn quad(quad: N3Quad) -> Result<Quad, RdfCodecError> {
        Ok(Quad::new(
            Self::subject(quad.subject)?,
            Self::predicate(quad.predicate)?,
            Self::object(quad.object)?,
            quad.graph_name,
        ))
    }

    fn subject(term: N3Term) -> Result<NamedOrBlankNode, RdfCodecError> {
        match term {
            N3Term::NamedNode(node) => Ok(node.into()),
            N3Term::BlankNode(node) => Ok(node.into()),
            term => {
                Err(Self::invalid(format!(
                    "{term} is not an RDF subject"
                )))
            },
        }
    }

    fn predicate(term: N3Term) -> Result<NamedNode, RdfCodecError> {
        match term {
            N3Term::NamedNode(node) => Ok(node),
            term => {
                Err(Self::invalid(format!(
                    "{term} is not an RDF predicate"
                )))
            },
        }
    }

    fn object(term: N3Term) -> Result<Term, RdfCodecError> {
        match term {
            N3Term::NamedNode(node) => Ok(node.into()),
            N3Term::BlankNode(node) => Ok(node.into()),
            N3Term::Literal(literal) => Ok(literal.into()),
            term @ N3Term::Variable(_) => {
                Err(Self::invalid(format!(
                    "{term} is not an RDF object"
                )))
            },
        }
    }
}
