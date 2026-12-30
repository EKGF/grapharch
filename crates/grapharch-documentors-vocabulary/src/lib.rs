//! Vocabulary Documentor Suite: annotated terms, term tables, vocabulary
//! references, SKOS, SHACL queries and the OWL and SHACL resource
//! documentors.

pub(crate) mod annotated_term;
mod property_links;
pub(crate) mod query_caption;
pub(crate) mod query_display;
pub(crate) mod resource;
pub(crate) mod resource_kinds;
pub(crate) mod run_in_headings;
pub(crate) mod shacl_queries;
pub mod skos;
pub(crate) mod source_value;
pub(crate) mod term_body;
pub(crate) mod term_facts;
pub mod term_table;
pub(crate) mod value_defects;
pub(crate) mod vocabulary_reference;

pub use {
    annotated_term::AnnotatedTermDocumentor,
    resource_kinds::{
        OwlClassDocumentor,
        OwlDatatypePropertyDocumentor,
        OwlObjectPropertyDocumentor,
        OwlOntologyDocumentor,
        ShaclNodeShapeDocumentor,
        ShaclPropertyShapeDocumentor,
    },
    vocabulary_reference::VocabularyReferenceDocumentor,
};
