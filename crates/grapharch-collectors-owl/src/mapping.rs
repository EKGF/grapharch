//! OWL 2 document events to RDF statements, one axiom at a time, through
//! `owl-rdf-mapping` (OWL 2 Mapping to RDF Graphs, Table 1).
use {
    anyhow::{Result, ensure},
    grapharch_core::{owl_codec::OwlEvent, rdf_codec::TermBridge},
    iri_rfc3987::Iri,
    owl_rdf_mapping::{
        CancellationToken,
        Limits,
        map_axiom,
        map_ontology_header,
    },
    owl_structural_model::{Annotation, AnnotationValue, Axiom, OntologyId},
    oxrdf::{GraphName, Quad},
    rdf_structural_model::{BlankNodeId, Subject, Term, Triple},
};

const OWL_IMPORTS: &str = "http://www.w3.org/2002/07/owl#imports";

/// An OWL construct the RDF mapping left out, reported as a quality issue.
#[derive(Debug)]
pub(crate) enum Unmapped {
    /// An axiom `owl-rdf-mapping` does not map, or whose RDF the dataset
    /// cannot hold.
    Axiom {
        /// The structural axiom kind.
        kind:   String,
        /// Why it was not mapped.
        reason: String,
    },
    /// Annotations on an ontology annotation; the annotation itself is
    /// mapped.
    AnnotationAnnotations {
        /// The annotated annotation's property.
        property: String,
    },
}

/// What one event contributes: the statements to write, all validated
/// before the first is written, or why the event was left out.
pub(crate) enum Mapped {
    Quads(Vec<Quad>),
    Unmapped(Unmapped),
}

/// Maps the events of one OWL document.
pub(crate) struct OwlToRdf {
    base:     String,
    ontology: Option<Subject>,
    axioms:   u64,
    limits:   Limits,
    cancel:   CancellationToken,
}

impl OwlToRdf {
    /// A mapping for the document at `base`, which also scopes its blank
    /// nodes.
    pub(crate) fn new(base: &str) -> Self {
        Self {
            base:     base.to_owned(),
            ontology: None,
            axioms:   0,
            limits:   Limits::default(),
            cancel:   CancellationToken::default(),
        }
    }

    fn iri(text: String) -> Result<Iri<String>> {
        Iri::parse_owned(text).map_err(|(error, text)| {
            anyhow::anyhow!("invalid IRI {text}: {error}")
        })
    }

    /// A blank-node scope no other axiom of the document shares.
    fn axiom_scope(&mut self) -> Result<Iri<String>> {
        self.axioms += 1;
        Self::iri(format!(
            "{}#grapharch-owl-axiom-{}",
            self.base, self.axioms
        ))
    }

    fn quads(triples: &[Triple]) -> Result<Vec<Quad>, String> {
        // bounded: the mapper caps one axiom's triples (`Limits::max_triples`).
        triples
            .iter()
            .map(|triple| {
                TermBridge::quad_of_triple(triple, GraphName::DefaultGraph)
                    .map_err(|error| error.to_string())
            })
            .collect()
    }

    fn ontology(&self) -> Result<&Subject> {
        self.ontology.as_ref().ok_or_else(|| {
            anyhow::anyhow!(
                "an OWL document must declare its ontology before imports, \
                 annotations and axioms"
            )
        })
    }

    fn header(&mut self, id: &OntologyId) -> Result<Mapped> {
        ensure!(
            self.ontology.is_none(),
            "an OWL document declares more than one ontology"
        );
        let anonymous = if id.is_anonymous() {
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
        // bounded: the identity and version triples of one ontology.
        let triples: Vec<Triple> =
            map_ontology_header(id, anonymous.as_ref(), std::iter::empty())?
                .collect();
        self.ontology = Some(triples[0].subject().clone());
        Self::quads(&triples)
            .map(Mapped::Quads)
            .map_err(anyhow::Error::msg)
    }

    fn import(&self, iri: Iri<String>) -> Result<Mapped> {
        let triple = Triple::new(
            self.ontology()?.clone(),
            Self::iri(OWL_IMPORTS.to_owned())?,
            Term::Iri(iri),
        );
        Self::quads(&[triple])
            .map(Mapped::Quads)
            .map_err(anyhow::Error::msg)
    }

    fn annotation(&self, annotation: &Annotation) -> Result<Mapped> {
        if !annotation.annotations().is_empty() {
            return Ok(Mapped::Unmapped(
                Unmapped::AnnotationAnnotations {
                    property: annotation.property().as_str().to_owned(),
                },
            ))
        }
        let value = match annotation.value() {
            AnnotationValue::Iri(iri) => Term::Iri(iri.clone()),
            AnnotationValue::Literal(literal) => Term::Literal(literal.clone()),
            AnnotationValue::AnonymousIndividual(node) => {
                Term::BlankNode(node.clone())
            },
        };
        let triple = Triple::new(
            self.ontology()?.clone(),
            annotation.property().clone(),
            value,
        );
        Ok(match Self::quads(&[triple]) {
            Ok(quads) => Mapped::Quads(quads),
            Err(reason) => {
                Mapped::Unmapped(Unmapped::Axiom {
                    kind: "OntologyAnnotation".to_owned(),
                    reason,
                })
            },
        })
    }

    fn axiom(&mut self, axiom: &Axiom) -> Result<Mapped> {
        self.ontology()?;
        let kind = format!("{:?}", axiom.kind());
        let scope = self.axiom_scope()?;
        Ok(
            match map_axiom(axiom, scope, &self.limits, &self.cancel) {
                Ok(mapped) => {
                    match Self::quads(&mapped.triples) {
                        Ok(quads) => Mapped::Quads(quads),
                        Err(reason) => {
                            Mapped::Unmapped(Unmapped::Axiom { kind, reason })
                        },
                    }
                },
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
    pub(crate) fn event(&mut self, event: &OwlEvent) -> Result<Mapped> {
        match event {
            OwlEvent::Prefix { .. } => Ok(Mapped::Quads(Vec::new())),
            OwlEvent::Ontology(id) => self.header(id),
            OwlEvent::Import(iri) => self.import(iri.clone()),
            OwlEvent::OntologyAnnotation(annotation) => {
                self.annotation(annotation)
            },
            OwlEvent::Axiom(axiom) => self.axiom(axiom),
        }
    }
}
