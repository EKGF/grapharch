//! The classes that share a superclass with a class they are disjoint with.
use {
    super::read::{OWL, RDF, RDFS},
    oxrdf::NamedNode,
};

/// The shared superclass of a disjoint class, so that disjoint siblings can
/// form a generalization set.
///
/// Each way to be disjoint names the superclasses itself. Joined to a union
/// of the three, the subclass assertions of the whole dataset were read for
/// every class.
pub(crate) fn pattern(subject: &NamedNode) -> String {
    let shared =
        format!("?s <{RDFS}subClassOf> ?o . {subject} <{RDFS}subClassOf> ?o .");
    format!(
        r#"
{{ {subject} <{OWL}disjointWith> ?s . {shared} }} UNION
{{ ?s <{OWL}disjointWith> {subject} . {shared} }} UNION
{{ ?all a <{OWL}AllDisjointClasses> ; <{OWL}members> ?list .
  ?list <{RDF}rest>*/<{RDF}first> {subject} . ?list <{RDF}rest>*/<{RDF}first> ?s . FILTER(?s != {subject}) {shared} }}
BIND(<{RDFS}subClassOf> AS ?p) BIND(?s AS ?group)
"#
    )
}
