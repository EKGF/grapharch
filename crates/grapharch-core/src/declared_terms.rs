//! The terms of the GraphArch namespace this engine declares. Publication
//! definitions may use only those: an undeclared term means the definitions
//! need a newer GraphArch, or contain a mistake, and silently ignoring it
//! would build as if the statement were absent.
use {
    super::{
        dataset::{CONTROL, Dataset},
        view::RevisionView,
    },
    crate::{
        namespace::{NAMESPACE, RDF_TYPE, term},
        rdf_codec::RdfDocument,
    },
    anyhow::{Context, Result, bail},
    oxrdf::{NamedOrBlankNode, Term},
    std::{collections::HashSet, fmt},
    tokio::sync::OnceCell,
};

/// The base IRI of the shipped sources, which name every term absolutely.
const NAMESPACE_DOCUMENT: &str = "https://ekgf.org/ontology/grapharch";

/// The vocabulary, shapes and catalogues that declare GraphArch terms.
const DECLARATIONS: [&str; 22] = [
    include_str!("../ontology/publication.ttl"),
    include_str!("../ontology/reasoning.ttl"),
    include_str!("../ontology/issue-kinds.ttl"),
    include_str!("../ontology/publication.shacl.ttl"),
    include_str!("../ontology/collectors.ttl"),
    include_str!("../ontology/conformance-languages.ttl"),
    include_str!("../ontology/doc-component-categories.ttl"),
    include_str!("../ontology/document-types.ttl"),
    include_str!("../ontology/documentation.ttl"),
    include_str!("../ontology/documentors.ttl"),
    include_str!("../ontology/rdf-formats.ttl"),
    include_str!("../ontology/repository.ttl"),
    include_str!("../ontology/code.ttl"),
    include_str!("../ontology/renderers.ttl"),
    include_str!("../ontology/showcase-runners.ttl"),
    include_str!("../ontology/themes.ttl"),
    include_str!("../ontology/mkdocs-import.ttl"),
    include_str!("../ontology/website-presentation.ttl"),
    include_str!("../ontology/chapters.ttl"),
    include_str!("../ontology/data.ttl"),
    include_str!("../ontology/use-cases.ttl"),
    include_str!("../ontology/vendoring.ttl"),
];

/// How a statement uses a GraphArch term.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermRole {
    /// The term is the predicate of a statement.
    Predicate,
    /// The term is the class of an `rdf:type` statement.
    Class,
    /// The term is the value of a GraphArch predicate.
    Individual,
}

impl TermRole {
    /// Every role, in the order a definition is checked.
    pub(crate) const ALL: [Self; 3] =
        [Self::Predicate, Self::Class, Self::Individual];

    pub fn name(self) -> &'static str {
        match self {
            Self::Predicate => "predicate",
            Self::Class => "class",
            Self::Individual => "individual",
        }
    }

    /// SPARQL pattern binding `?term` in this role.
    pub(crate) fn pattern(self) -> String {
        match self {
            Self::Predicate => "?subject ?term ?object".to_owned(),
            Self::Class => format!("?subject <{RDF_TYPE}> ?term"),
            Self::Individual => {
                format!(
                    "?subject ?predicate ?term FILTER(isIRI(?term) && \
                     STRSTARTS(STR(?predicate), \"{NAMESPACE}\") && \
                     ?predicate != <{RDF_TYPE}>)"
                )
            },
        }
    }
}

/// A GraphArch term that this release does not declare, with where
/// definitions used it.
#[derive(Debug)]
pub(crate) struct UnknownTerm {
    term:   String,
    role:   TermRole,
    source: String,
}

impl UnknownTerm {
    pub(crate) fn new(term: &str, role: TermRole, source: &str) -> Self {
        Self {
            term: term.to_owned(),
            role,
            source: source.to_owned(),
        }
    }
}

impl fmt::Display for UnknownTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let local = self.term.strip_prefix(NAMESPACE).unwrap_or(&self.term);
        write!(
            f,
            "definitions in {} use ga:{local} ({}) as a {}, which GraphArch \
             {} does not declare; this term may need a newer GraphArch \
             release, or the definitions contain a mistake",
            self.source,
            self.term,
            self.role.name(),
            env!("CARGO_PKG_VERSION")
        )
    }
}

impl std::error::Error for UnknownTerm {}

/// The GraphArch namespace as this release declares it.
#[derive(Debug)]
pub struct Vocabulary {
    // bounded: the compile-time vocabulary, independent of any corpus.
    declared: HashSet<String>,
}

impl Vocabulary {
    /// The vocabulary this release ships, read once.
    pub async fn shipped() -> Result<&'static Self> {
        static SHIPPED: OnceCell<Vocabulary> = OnceCell::const_new();
        SHIPPED.get_or_try_init(Self::read).await
    }

    async fn read() -> Result<Self> {
        let mut declared = HashSet::new();
        for source in DECLARATIONS {
            let mut statements =
                RdfDocument::turtle(source, NAMESPACE_DOCUMENT).reader()?;
            while let Some(quad) = statements
                .next_quad()
                .await
                .context("shipped GraphArch vocabulary")?
            {
                if let NamedOrBlankNode::NamedNode(subject) = quad.subject &&
                    subject.as_str().starts_with(NAMESPACE)
                {
                    declared.insert(subject.into_string());
                }
            }
        }
        Ok(Self { declared })
    }

    /// Whether `iri` belongs to the GraphArch namespace.
    pub(crate) fn owns(iri: &str) -> bool { iri.starts_with(NAMESPACE) }

    /// Whether this release declares `iri`.
    pub(crate) fn declares(&self, iri: &str) -> bool {
        self.declared.contains(iri)
    }

    /// Reject `iri` when it is a GraphArch term this release does not declare.
    pub(crate) fn require(
        &self,
        iri: &str,
        role: TermRole,
        source: &str,
    ) -> Result<()> {
        if Self::owns(iri) && !self.declares(iri) {
            bail!(UnknownTerm::new(iri, role, source))
        }
        Ok(())
    }

    /// The first undeclared GraphArch term `quad` uses as a predicate, class
    /// or individual, if any.
    pub fn unknown_in(&self, quad: &oxrdf::Quad) -> Option<(String, TermRole)> {
        let predicate = quad.predicate.as_str();
        if Self::owns(predicate) && !self.declares(predicate) {
            return Some((predicate.to_owned(), TermRole::Predicate))
        }
        let Term::NamedNode(object) = &quad.object else {
            return None
        };
        let role = if predicate == RDF_TYPE {
            TermRole::Class
        } else if Self::owns(predicate) {
            TermRole::Individual
        } else {
            return None
        };
        (Self::owns(object.as_str()) && !self.declares(object.as_str()))
            .then(|| (object.as_str().to_owned(), role))
    }

    /// Reject every undeclared GraphArch term a definitions store uses;
    /// `source` names the file the definitions were read from.
    pub fn require_store(
        &self,
        store: &oxigraph::store::Store,
        source: &str,
    ) -> Result<()> {
        for quad in store.iter() {
            let quad = quad?;
            self.require(
                quad.predicate.as_str(),
                TermRole::Predicate,
                source,
            )?;
            let ga_predicate = Self::owns(quad.predicate.as_str());
            if let Term::NamedNode(object) = &quad.object {
                if quad.predicate.as_str() == RDF_TYPE {
                    self.require(object.as_str(), TermRole::Class, source)?;
                } else if ga_predicate {
                    self.require(
                        object.as_str(),
                        TermRole::Individual,
                        source,
                    )?;
                }
            }
        }
        Ok(())
    }
}

impl RevisionView {
    /// Reject the first undeclared GraphArch term this revision uses as a
    /// predicate, class or individual. A mention of such an IRI as the value
    /// of a foreign predicate is content and passes.
    pub async fn require_declared_terms(&self) -> Result<()> {
        let vocabulary = Vocabulary::shipped().await?;
        // The queries say where an undeclared term is used. One pass over the
        // statements tells whether there is one to look for.
        if self
            .dataset()
            .shows_any(self.revision(), |quad| {
                vocabulary.unknown_in(quad).is_some()
            })
            .await? ==
            Some(false)
        {
            return Ok(());
        }
        for role in TermRole::ALL {
            let pattern = self.pattern(&role.pattern(), 0);
            let mut rows = self
                .dataset()
                .select(format!(
                    "SELECT DISTINCT ?term ?origin WHERE {{ {pattern} GRAPH \
                     <{CONTROL}> {{ {} ?_attempt0 {} ?origin }} \
                     FILTER(isIRI(?term) && STRSTARTS(STR(?term), \
                     \"{NAMESPACE}\")) }}",
                    Dataset::logical_attempt(0),
                    term("source")
                ))
                .await?;
            while let Some(row) = rows.next().await? {
                let Term::NamedNode(term) = &row["term"] else {
                    continue
                };
                let source = match row.get("origin") {
                    Some(Term::Literal(origin)) => origin.value().to_owned(),
                    _ => "the project definitions".to_owned(),
                };
                vocabulary.require(term.as_str(), role, &source)?;
            }
        }
        Ok(())
    }
}
