//! The terms this suite recognises and writes.
use oxrdf::NamedNode;

const USE_CASE: &str = "https://ekgf.org/ontology/use-case#";
const STORY: &str = "https://ekgf.org/ontology/story#";
const STORY_SPARQL: &str = "https://ekgf.org/ontology/story-impl-sparql#";
pub(crate) const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
/// The namespace every use case definition names, as written in a file.
pub(crate) const MARKER: &[u8] = b"ekgf.org/ontology/use-case";
const DCAT: &str = "http://www.w3.org/ns/dcat#";
const DCT: &str = "http://purl.org/dc/terms/";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

pub(crate) fn is_use_case(iri: &str) -> bool {
    iri.strip_prefix(USE_CASE) == Some("UseCase")
}

pub(crate) fn is_stereotype(iri: &str) -> bool {
    iri.strip_prefix(USE_CASE) == Some("UseCaseStereoType")
}

pub(crate) fn is_story(iri: &str) -> bool {
    iri.strip_prefix(STORY) == Some("Story")
}

pub(crate) fn is_slug(iri: &str) -> bool {
    matches!(
        iri,
        "https://ekgf.org/ontology/api#slug" |
            "https://ekgf.org/ontology/annotation#slug"
    )
}

pub(crate) fn is_file_name(iri: &str) -> bool {
    iri.strip_prefix(STORY_SPARQL) == Some("fileName")
}

/// The predicate that holds an implementation's query text.
pub(crate) fn query_text() -> NamedNode {
    NamedNode::new_unchecked(format!("{STORY_SPARQL}sparql"))
}

pub(crate) fn dcat(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{DCAT}{local}"))
}

pub(crate) fn dct(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{DCT}{local}"))
}

pub(crate) fn xsd(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{XSD}{local}"))
}
