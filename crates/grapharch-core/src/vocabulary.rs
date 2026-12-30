//! Vocabulary terms that several stages read or write.

/// Markdown description annotation of a documented resource.
pub const MARKDOWN_DESCRIPTION: &str =
    "https://ekgf.org/ontology/annotation#markdownDescription";

/// Source-owned ontology introductions, from synopsis to supplementary comment.
/// Cards select the first available annotation; full introductions retain all
/// distinct selected paragraphs in this same order.
pub const ONTOLOGY_DESCRIPTIONS: [&str; 8] = [
    "http://purl.org/dc/terms/abstract",
    // The abstract of a file in the metadata of older OMG specifications.
    "http://www.omg.org/techprocess/ab/SpecificationMetadata/fileAbstract",
    "http://purl.org/dc/terms/description",
    "http://purl.org/dc/elements/1.1/description",
    "http://www.w3.org/2004/02/skos/core#definition",
    "http://www.w3.org/ns/prov#definition",
    "http://www.w3.org/ns/shacl#description",
    "http://www.w3.org/2000/01/rdf-schema#comment",
];

/// The section role of a repository licence page's placement: a website
/// lists it last, and a companion PDF sets it as an appendix in notice type.
pub const LICENCE_ROLE: &str = "repository-license";

/// Local name of the class of one architecture decision record page.
pub const ADR_RECORD_CLASS: &str = "ArchitectureDecisionRecord";
/// Local name of the class of the architecture decision record index page.
pub const ADR_INDEX_CLASS: &str = "ArchitectureDecisionRecordIndex";

/// The annotations that name or describe a term. A source may give a term
/// several values of one of them, all of which are kept.
pub const TERM_ANNOTATIONS: [&str; 11] = [
    "http://www.w3.org/2000/01/rdf-schema#label",
    "http://www.w3.org/2004/02/skos/core#prefLabel",
    "http://purl.org/dc/terms/title",
    "http://purl.org/dc/elements/1.1/title",
    "http://www.w3.org/ns/shacl#name",
    "http://www.w3.org/ns/shacl#description",
    "http://purl.org/dc/elements/1.1/description",
    "http://www.w3.org/ns/prov#definition",
    "http://purl.org/dc/terms/description",
    "http://www.w3.org/2004/02/skos/core#definition",
    MARKDOWN_DESCRIPTION,
];
