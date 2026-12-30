//! The vocabularies whose prefixes need no declaration.

/// Prefixes of widely reused vocabularies, applied to every publication.
/// Source declarations outrank them.
pub(super) const WELL_KNOWN: [(&str, &str); 23] = [
    (
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
        "rdf",
    ),
    ("http://www.w3.org/2000/01/rdf-schema#", "rdfs"),
    ("http://www.w3.org/2002/07/owl#", "owl"),
    ("http://www.w3.org/2001/XMLSchema#", "xsd"),
    ("http://www.w3.org/ns/shacl#", "sh"),
    ("http://www.w3.org/2004/02/skos/core#", "skos"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://purl.org/dc/terms/", "dct"),
    ("http://www.w3.org/ns/dcat#", "dcat"),
    ("http://www.w3.org/ns/prov#", "prov"),
    ("http://purl.org/vocab/vann/", "vann"),
    ("http://xmlns.com/foaf/0.1/", "foaf"),
    ("https://schema.org/", "schema"),
    ("http://www.w3.org/2006/time#", "time"),
    ("http://www.w3.org/ns/odrl/2/", "odrl"),
    ("http://www.w3.org/ns/org#", "org"),
    ("http://www.w3.org/ns/dx/prof/", "prof"),
    ("http://www.w3.org/ns/dx/prof/role/", "role"),
    (
        "https://www.omg.org/spec/Commons/PartiesAndSituations/",
        "cmns-pts",
    ),
    (
        "https://www.omg.org/spec/Commons/RolesAndCompositions/",
        "cmns-rlcmp",
    ),
    (
        "https://www.omg.org/spec/Commons/Organizations/",
        "cmns-org",
    ),
    (
        "https://www.omg.org/spec/Commons/Classifiers/",
        "cmns-cls",
    ),
    (
        "https://www.omg.org/spec/Commons/Designators/",
        "cmns-dsg",
    ),
];
