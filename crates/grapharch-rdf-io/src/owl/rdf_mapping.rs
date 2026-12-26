//! OWL 2 document events to RDF statements, one event at a time, through
//! `owl-rdf-mapping` (OWL 2 Mapping to RDF Graphs, Table 1).
use {
    super::OwlEvent,
    anyhow::{Result, ensure},
    iri_rfc3987::Iri,
    owl_rdf_mapping::{
        CancellationToken,
        HeaderItem,
        HeaderItems,
        Limits,
        OntologyHeader,
        TripleSink,
        emit_axiom,
    },
    owl_structural_model::{Axiom, OntologyId},
    rdf_structural_model::{BlankNodeId, Triple},
    std::convert::Infallible,
};

/// An OWL construct the RDF mapping left out.
#[derive(Debug)]
pub enum Unmapped {
    /// An axiom `owl-rdf-mapping` does not map.
    Axiom {
        /// The structural axiom kind.
        kind:   String,
        /// Why it was not mapped.
        reason: String,
    },
    /// An import or ontology annotation `owl-rdf-mapping` does not map.
    Header {
        /// Why it was not mapped.
        reason: String,
    },
}

/// What one event contributes: its RDF statements, or why it was left out.
pub enum Mapped {
    /// The statements, in mapping order.
    Triples(Vec<Triple>),
    /// Why the event contributes nothing.
    Unmapped(Unmapped),
}

/// Collects the statements of one event. bounded: the mapper charges every
/// statement of one event against its `Limits`.
#[derive(Default)]
struct Statements(Vec<Triple>);

impl TripleSink for Statements {
    type Error = Infallible;

    async fn emit(&mut self, triple: Triple) -> Result<(), Infallible> {
        self.0.push(triple);
        Ok(())
    }
}

/// One header item, offered once.
struct Single(Option<HeaderItem>);

impl HeaderItems for Single {
    type Error = Infallible;

    async fn next(&mut self) -> Result<Option<HeaderItem>, Infallible> {
        Ok(self.0.take())
    }
}

/// The ontology a document declares, with the statements naming it.
struct Declared {
    header:   OntologyHeader,
    identity: Vec<Triple>,
}

/// Maps the events of one OWL document.
pub struct OwlToRdf {
    base:     String,
    ontology: Option<Declared>,
    scopes:   u64,
    limits:   Limits,
    cancel:   CancellationToken,
}

impl OwlToRdf {
    /// The fragment that, followed by the event number, names each event's
    /// blank-node scope beneath the document's base IRI.
    pub const SCOPE_FRAGMENT: &str = "#grapharch-owl-";

    /// A mapping for the document at `base`, which also scopes its blank
    /// nodes.
    pub fn new(base: &str) -> Self {
        Self {
            base:     base.to_owned(),
            ontology: None,
            scopes:   0,
            limits:   Limits::default(),
            cancel:   CancellationToken::default(),
        }
    }

    fn iri(text: String) -> Result<Iri<String>> {
        Iri::parse_owned(text).map_err(|(error, text)| {
            anyhow::anyhow!("invalid IRI {text}: {error}")
        })
    }

    /// A blank-node scope no other event of the document shares.
    fn scope(&mut self) -> Result<Iri<String>> {
        self.scopes += 1;
        Self::iri(format!(
            "{}#grapharch-owl-{}",
            self.base, self.scopes
        ))
    }

    fn declared(&self) -> Result<&Declared> {
        self.ontology.as_ref().ok_or_else(|| {
            anyhow::anyhow!(
                "an OWL document must declare its ontology before imports, \
                 annotations and axioms"
            )
        })
    }

    async fn header(&mut self, id: &OntologyId) -> Result<Mapped> {
        ensure!(
            self.ontology.is_none(),
            "an OWL document declares more than one ontology"
        );
        let anonymous = if id.ontology_iri().is_none() {
            Some(
                BlankNodeId::try_new(
                    Self::iri(self.base.clone())?,
                    "ontology".to_owned(),
                )
                .map_err(|error| anyhow::anyhow!("{error}"))?,
            )
        } else {
            None
        };
        let header = OntologyHeader::try_new(id, anonymous)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let scope = self.scope()?;
        let mut statements = Statements::default();
        header
            .emit(
                &mut Single(None),
                scope,
                &self.limits,
                &self.cancel,
                &mut statements,
            )
            .await
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        self.ontology =
            Some(Declared { header, identity: statements.0.clone() });
        Ok(Mapped::Triples(statements.0))
    }

    /// An import or an ontology annotation, without the identity
    /// statements the header mapping repeats for each item.
    async fn header_item(&mut self, item: HeaderItem) -> Result<Mapped> {
        let scope = self.scope()?;
        let declared = self.declared()?;
        let mut statements = Statements::default();
        let emitted = declared
            .header
            .emit(
                &mut Single(Some(item)),
                scope,
                &self.limits,
                &self.cancel,
                &mut statements,
            )
            .await;
        Ok(match emitted {
            Ok(()) => {
                Mapped::Triples(
                    statements
                        .0
                        .into_iter()
                        .filter(|triple| !declared.identity.contains(triple))
                        .collect(),
                )
            },
            Err(error) => {
                Mapped::Unmapped(Unmapped::Header { reason: error.to_string() })
            },
        })
    }

    async fn axiom(&mut self, axiom: &Axiom) -> Result<Mapped> {
        self.declared()?;
        let kind = format!("{:?}", axiom.kind());
        let scope = self.scope()?;
        let mut statements = Statements::default();
        Ok(
            match emit_axiom(
                axiom,
                scope,
                &self.limits,
                &self.cancel,
                &mut statements,
            )
            .await
            {
                Ok(_) => Mapped::Triples(statements.0),
                Err(error) => {
                    Mapped::Unmapped(Unmapped::Axiom {
                        kind,
                        reason: error.to_string(),
                    })
                },
            },
        )
    }

    /// The statements of one event. Prefix declarations contribute none.
    pub async fn event(&mut self, event: &OwlEvent) -> Result<Mapped> {
        match event {
            OwlEvent::Prefix { .. } => Ok(Mapped::Triples(Vec::new())),
            OwlEvent::Ontology(id) => self.header(id).await,
            OwlEvent::Import(import) => {
                self.header_item(HeaderItem::Import(import.iri().clone()))
                    .await
            },
            OwlEvent::OntologyAnnotation(annotation) => {
                self.header_item(HeaderItem::Annotation(
                    annotation.as_ref().clone(),
                ))
                .await
            },
            OwlEvent::Axiom(axiom) => self.axiom(axiom).await,
        }
    }
}
