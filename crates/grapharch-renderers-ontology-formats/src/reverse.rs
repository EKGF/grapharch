//! The whole-document reverse mapping, pulled one outcome at a time.
use {
    grapharch_rdf_io::owl::{ImportEntry, OwlEvent},
    owl_rdf_mapping::{DocumentItem, HeaderItem, MappingError},
};

/// One outcome of the reverse mapping.
pub(crate) enum Reversed {
    /// A mapped document event.
    Event(OwlEvent),
    /// A main triple the mapping refused, with the reason.
    Refused(MappingError),
}

impl Reversed {
    /// The event of one mapped document item.
    pub(crate) fn event(item: DocumentItem) -> OwlEvent {
        match item {
            DocumentItem::Ontology(id) => OwlEvent::Ontology(id),
            DocumentItem::Header(HeaderItem::Import(iri)) => {
                OwlEvent::Import(ImportEntry::new(iri))
            },
            DocumentItem::Header(HeaderItem::Annotation(annotation)) => {
                OwlEvent::OntologyAnnotation(Box::new(annotation))
            },
            DocumentItem::Axiom(axiom) => OwlEvent::Axiom(axiom),
        }
    }
}
