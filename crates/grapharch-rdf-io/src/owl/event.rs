//! The document events every OWL syntax reader yields.
use {
    iri_rfc3987::Iri,
    owl_json_codec::ImportEntry,
    owl_structural_model::{Annotation, Axiom, Entity, OntologyId},
};

/// One event of an OWL 2 document, independent of its syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwlEvent {
    /// A prefix declaration, kept for writers.
    Prefix {
        /// The prefix label, empty for the default prefix.
        name:      String,
        /// The namespace IRI.
        namespace: Iri<String>,
    },
    /// The ontology's identity.
    Ontology(OntologyId),
    /// A direct import, with the locations OWL/JSON may state for it; no
    /// other syntax has them. Reading a document never fetches them.
    Import(ImportEntry),
    /// An annotation of the ontology.
    OntologyAnnotation(Box<Annotation>),
    /// One structural axiom.
    Axiom(Box<Axiom>),
}

impl OwlEvent {
    /// The declaration of `property` as an annotation property.
    pub fn annotation_property(property: Iri<String>) -> Self {
        Self::Axiom(Box::new(Axiom::declaration(
            Entity::annotation_property(property),
        )))
    }

    pub(super) fn functional(
        event: owl_functional_codec::Event,
    ) -> Option<Self> {
        use owl_functional_codec::Event;
        Some(match event {
            Event::Prefix { name, namespace } => {
                Self::Prefix { name, namespace }
            },
            Event::Ontology(id) => Self::Ontology(id),
            Event::Import(iri) => Self::Import(ImportEntry::new(iri)),
            Event::OntologyAnnotation(annotation) => {
                Self::OntologyAnnotation(annotation)
            },
            Event::Axiom(axiom) => Self::Axiom(axiom),
            Event::End => return None,
        })
    }

    pub(super) fn manchester(
        event: owl_manchester_codec::DocumentEvent,
    ) -> Option<Self> {
        use owl_manchester_codec::DocumentEvent as Event;
        Some(match event {
            Event::Prefix { name, namespace } => {
                Self::Prefix { name, namespace }
            },
            Event::Ontology(id) => Self::Ontology(id),
            Event::Import(iri) => Self::Import(ImportEntry::new(iri)),
            Event::OntologyAnnotation(annotation) => {
                Self::OntologyAnnotation(annotation)
            },
            Event::Axiom(axiom) => Self::Axiom(axiom),
            Event::End => return None,
        })
    }

    pub(super) fn owl_xml(event: owl_xml_codec::OntologyEvent) -> Self {
        use owl_xml_codec::OntologyEvent as Event;
        match event {
            Event::Prefix { name, iri } => {
                Self::Prefix {
                    name:      name.as_str().to_owned(),
                    namespace: iri,
                }
            },
            Event::Ontology(id) => Self::Ontology(id),
            Event::Import(iri) => Self::Import(ImportEntry::new(iri)),
            Event::OntologyAnnotation(annotation) => {
                Self::OntologyAnnotation(annotation)
            },
            Event::Axiom(axiom) => Self::Axiom(axiom),
        }
    }
}
