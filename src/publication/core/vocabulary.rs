//! Vocabulary terms that several stages read or write.

/// Markdown description annotation of a documented resource.
pub(crate) const MARKDOWN_DESCRIPTION: &str =
    "https://ekgf.org/ontology/annotation#markdownDescription";

/// Source-owned ontology introductions, from synopsis to supplementary comment.
/// Cards select the first available annotation; full introductions retain all
/// distinct selected paragraphs in this same order.
pub(crate) const ONTOLOGY_DESCRIPTIONS: [&str; 7] = [
    "http://purl.org/dc/terms/abstract",
    "http://purl.org/dc/terms/description",
    "http://purl.org/dc/elements/1.1/description",
    "http://www.w3.org/2004/02/skos/core#definition",
    "http://www.w3.org/ns/prov#definition",
    "http://www.w3.org/ns/shacl#description",
    "http://www.w3.org/2000/01/rdf-schema#comment",
];

/// The section role of a repository licence page's placement: a website
/// lists it last, and a companion PDF sets it as an appendix in notice type.
pub(crate) const LICENCE_ROLE: &str = "repository-license";

/// Local name of the class of one architecture decision record page.
pub(crate) const ADR_RECORD_CLASS: &str = "ArchitectureDecisionRecord";
/// Local name of the class of the architecture decision record index page.
pub(crate) const ADR_INDEX_CLASS: &str = "ArchitectureDecisionRecordIndex";
