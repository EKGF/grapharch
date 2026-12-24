//! Bounded queries over the exact collected revision. Every edge can come from
//! a different source contribution.
use grapharch_core::view::RevisionView;

pub(super) const DATA_ELEMENT_NS: &str =
    "https://ekgf.org/ontology/data-element#";
pub(super) const DCT: &str = "http://purl.org/dc/terms/";
pub(super) const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub(super) const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
pub(super) const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";

pub(super) const LABELS: [&str; 3] = [
    "http://www.w3.org/2004/02/skos/core#prefLabel",
    "http://www.w3.org/2000/01/rdf-schema#label",
    "http://purl.org/dc/terms/title",
];
/// Most data elements, links from them or to them, and statements about
/// them that one website documents; the others are counted as left out.
pub(super) const MAX_ELEMENTS: usize = 8192;
pub(super) const MAX_EDGES: usize = 131_072;
pub(super) const MAX_FACTS: usize = 524_288;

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
        "?element ?manifestation",
        &format!("{} {}", element(view, 0), membership(view, 1)),
        " ?element ?manifestation",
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
                "VALUES ?context {{ <{DATA_ELEMENT_NS}foundIn> \
                 <{DATA_ELEMENT_NS}statementPosition> }}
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
        format!("<{DATA_ELEMENT_NS}manifestationValue>"),
        format!("<{DATA_ELEMENT_NS}manifestationResource>"),
        format!("<{DATA_ELEMENT_NS}foundIn>"),
        format!("<{DATA_ELEMENT_NS}statementPosition>"),
        format!("<{DATA_ELEMENT_NS}sourceRepository>"),
        format!("<{DATA_ELEMENT_NS}sourceCommit>"),
        format!("<{DATA_ELEMENT_NS}sourcePath>"),
        format!("<{DATA_ELEMENT_NS}sourceLine>"),
        format!("<{DATA_ELEMENT_NS}sourceColumn>"),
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
        &format!("?element a <{DATA_ELEMENT_NS}DataElement> ."),
        index,
    )
}

fn membership(view: &RevisionView, index: u16) -> String {
    format!(
        "{{ VALUES ?relationship {{
            <{DATA_ELEMENT_NS}manifestation>
            <{DATA_ELEMENT_NS}preferredManifestation>
            <{DATA_ELEMENT_NS}preferredBusinessTerm>
            <{DATA_ELEMENT_NS}preferredQueryParameterManifestation>
            <{DATA_ELEMENT_NS}preferredResultColumnManifestation>
        }} {} }}",
        view.pattern("?element ?relationship ?manifestation .", index),
    )
}

fn sighting_scope(view: &RevisionView, index: u16) -> String {
    format!(
        "{} {} {}",
        element(view, index),
        membership(view, index + 1),
        view.pattern(
            &format!(
                "?sighting <{DATA_ELEMENT_NS}occurrenceOf> ?manifestation ."
            ),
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
            &format!(
                "?sighting a <{DATA_ELEMENT_NS}ManifestationOccurrence> ."
            ),
            index,
        ),
        view.pattern(
            &format!(
                "?sighting <{DATA_ELEMENT_NS}occurrenceOf> ?manifestation ."
            ),
            index + 1,
        ),
        element(view, index + 2),
        membership(view, index + 3),
    )
}
