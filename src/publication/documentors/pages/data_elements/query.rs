//! Bounded queries over the exact collected revision. Every edge can come from
//! a different source contribution.
use crate::publication::core::view::RevisionView;

pub(super) const CONCEPT: &str = "https://ekgf.org/ontology/concept#";
pub(super) const DCT: &str = "http://purl.org/dc/terms/";
pub(super) const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub(super) const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
pub(super) const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";

pub(super) const LABELS: [&str; 3] = [
    "http://www.w3.org/2004/02/skos/core#prefLabel",
    "http://www.w3.org/2000/01/rdf-schema#label",
    "http://purl.org/dc/terms/title",
];
pub(super) const DEFINITIONS: [&str; 3] = [
    "http://www.w3.org/2004/02/skos/core#definition",
    "http://purl.org/dc/terms/description",
    "http://www.w3.org/2000/01/rdf-schema#comment",
];

pub(super) const MAX_ELEMENTS: usize = 128;
pub(super) const MAX_EDGES: usize = 4096;
pub(super) const MAX_FACTS: usize = 16_384;

pub(super) fn elements(view: &RevisionView) -> String {
    select(
        "?element",
        &element(view, 0),
        " ?element",
        MAX_ELEMENTS,
    )
}

pub(super) fn manifestations(view: &RevisionView) -> String {
    select(
        "?element ?manifestation ?preferred",
        &format!("{} {}", element(view, 0), membership(view, 1)),
        " ?element ?manifestation ?preferred",
        MAX_EDGES,
    )
}

pub(super) fn sightings(view: &RevisionView) -> String {
    select(
        "?manifestation ?sighting ?resolved",
        &format!(
            "{{ {} BIND(true AS ?resolved) }} UNION {{ {} BIND(false AS \
             ?resolved) }}",
            sighting_scope(view, 0),
            unresolved_scope(view, 5),
        ),
        " ?manifestation ?sighting ?resolved",
        MAX_EDGES,
    )
}

pub(super) fn facts(view: &RevisionView) -> String {
    let subjects = format!(
        "{{ SELECT DISTINCT ?subject WHERE {{
            {{ {} BIND(?element AS ?subject) }}
            UNION {{ {} {} BIND(?manifestation AS ?subject) }}
            UNION {{ {{ {} }} UNION {{ {} }} BIND(?sighting AS ?subject) }}
            UNION {{ {} BIND(?manifestation AS ?subject) }}
            UNION {{ {{ {} }} UNION {{ {} }} {} }}
            }} }}",
        element(view, 0),
        element(view, 1),
        membership(view, 2),
        sighting_scope(view, 4),
        unresolved_scope(view, 9),
        unresolved_scope(view, 14),
        sighting_scope(view, 19),
        unresolved_scope(view, 24),
        view.pattern(
            &format!(
                "VALUES ?context {{ <{CONCEPT}foundIn> \
                 <{CONCEPT}statementPosition> }}
                 ?sighting ?context ?subject ."
            ),
            29,
        ),
    );
    let predicates = [
        format!("<{RDF}type>"),
        format!("<{DCT}identifier>"),
        format!("<{RDFS}comment>"),
        format!("<{RDFS}label>"),
        format!("<{SKOS}definition>"),
        format!("<{SKOS}prefLabel>"),
        format!("<{DCT}description>"),
        format!("<{DCT}title>"),
        format!("<{CONCEPT}manifestationValue>"),
        format!("<{CONCEPT}manifestationResource>"),
        format!("<{CONCEPT}foundIn>"),
        format!("<{CONCEPT}statementPosition>"),
        format!("<{CONCEPT}sourceRepository>"),
        format!("<{CONCEPT}sourceCommit>"),
        format!("<{CONCEPT}sourcePath>"),
        format!("<{CONCEPT}sourceLine>"),
        format!("<{CONCEPT}sourceColumn>"),
    ]
    .join(" ");
    select(
        "?subject ?predicate ?object",
        &format!(
            "{subjects} VALUES ?predicate {{ {predicates} }} {}",
            view.pattern("?subject ?predicate ?object .", 30),
        ),
        " ?subject ?predicate ?object",
        MAX_FACTS,
    )
}

fn select(fields: &str, body: &str, order: &str, limit: usize) -> String {
    format!(
        "SELECT DISTINCT {fields} WHERE {{ {body} }} ORDER BY{order} LIMIT {}",
        limit + 1
    )
}

fn element(view: &RevisionView, index: u16) -> String {
    view.pattern(
        &format!("?element a <{CONCEPT}DataElementConcept> ."),
        index,
    )
}

fn membership(view: &RevisionView, index: u16) -> String {
    format!(
        "{{ {{ VALUES ?relationship {{
            <{CONCEPT}hasManifestation>
            <{CONCEPT}preferredManifestation>
            <{CONCEPT}preferredBusinessTerm>
            <{CONCEPT}preferredQueryParameterManifestation>
            <{CONCEPT}preferredResultColumnManifestation>
          }} {}
          BIND(?relationship = <{CONCEPT}preferredBusinessTerm> AS ?preferred)
        }} UNION {{ {} BIND(false AS ?preferred) }} }}",
        view.pattern("?element ?relationship ?manifestation .", index),
        view.pattern(
            &format!("?manifestation <{CONCEPT}concept> ?element ."),
            index + 1
        ),
    )
}

fn sighting_scope(view: &RevisionView, index: u16) -> String {
    format!(
        "{} {} {}",
        element(view, index),
        membership(view, index + 1),
        view.pattern(
            &format!("?sighting <{CONCEPT}occurrenceOf> ?manifestation ."),
            index + 3
        ),
    )
}

// Keep explicitly observed sightings without any asserted membership in a
// declared data element. Labels and values are never used for matching.
fn unresolved_scope(view: &RevisionView, index: u16) -> String {
    format!(
        "{} {} FILTER NOT EXISTS {{ {} {} }}",
        view.pattern(
            &format!("?sighting a <{CONCEPT}ManifestationOccurrence> ."),
            index,
        ),
        view.pattern(
            &format!("?sighting <{CONCEPT}occurrenceOf> ?manifestation ."),
            index + 1,
        ),
        element(view, index + 2),
        membership(view, index + 3),
    )
}
